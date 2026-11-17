//! Tests for `QBitClient` using an axum one-shot server.
use std::net::SocketAddr;

use axum::{
    extract::Request,
    http::{header, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Router,
};
use tokio::net::TcpListener;

use super::*;
use flasharr_core::ports::Secret;

// ---- helpers ---------------------------------------------------------------

fn test_secret(value: &str) -> Secret {
    Secret::new(value)
}

/// Binds a one-shot axum server on 127.0.0.1:0 and returns the base URL.
async fn serve(router: Router) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr: SocketAddr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, router).await.unwrap();
    });
    format!("http://{}:{}", addr.ip(), addr.port())
}

/// A login handler that accepts any credentials and returns a cookie.
async fn ok_login() -> Response {
    (
        StatusCode::OK,
        [(header::SET_COOKIE, "SID=test123; Path=/")],
        "Ok.",
    )
        .into_response()
}

/// A login handler that returns a 403.
async fn reject_login() -> Response {
    StatusCode::FORBIDDEN.into_response()
}

fn client_for(base: &str) -> QBitClient {
    QBitClient::new(base, "admin", test_secret("adminpass")).unwrap()
}

// ---- construction ----------------------------------------------------------

#[test]
fn rejects_a_non_http_url() {
    assert!(
        QBitClient::new("ftp://host", "admin", test_secret("pw")).is_err(),
        "ftp:// must be rejected"
    );
}

#[test]
fn rejects_a_junk_url() {
    assert!(
        QBitClient::new("not-a-url", "admin", test_secret("pw")).is_err(),
        "not-a-url must be rejected"
    );
}

#[test]
fn accepts_http_and_https() {
    QBitClient::new("http://localhost:8080", "admin", test_secret("pw")).unwrap();
    QBitClient::new("https://qbit.example.com", "admin", test_secret("pw")).unwrap();
}

// ---- login -----------------------------------------------------------------

#[tokio::test]
async fn login_is_called_on_first_authed_request() {
    let app = Router::new()
        .route("/api/v2/auth/login", post(ok_login))
        .route("/api/v2/app/version", get(|| async { "5.0.0" }))
        .route("/api/v2/app/webapiVersion", get(|| async { "2.9.0" }));
    let base = serve(app).await;
    let client = client_for(&base);
    // app_info triggers a login (no cookie yet) then fetches two endpoints.
    let info = client.app_info().await.unwrap();
    assert_eq!(info.version, "5.0.0");
}

#[tokio::test]
async fn failed_login_returns_an_auth_error() {
    let app = Router::new().route("/api/v2/auth/login", post(reject_login));
    let base = serve(app).await;
    let client = client_for(&base);
    let result = client.app_info().await;
    assert!(
        matches!(result, Err(ref e) if *e.class() == flasharr_core::domain::ErrorClass::Auth),
        "expected Auth error, got {result:?}"
    );
}

#[tokio::test]
async fn cookie_is_reused_across_calls() {
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::Arc;
    let count = Arc::new(AtomicU32::new(0));
    let count2 = count.clone();
    let app = Router::new()
        .route(
            "/api/v2/auth/login",
            post(move || {
                let c = count2.clone();
                async move {
                    c.fetch_add(1, Ordering::SeqCst);
                    (
                        StatusCode::OK,
                        [(header::SET_COOKIE, "SID=abc; Path=/")],
                        "Ok.",
                    )
                        .into_response()
                }
            }),
        )
        .route("/api/v2/app/version", get(|| async { "5.0.0" }))
        .route("/api/v2/app/webapiVersion", get(|| async { "2.9.0" }));
    let base = serve(app).await;
    let client = client_for(&base);
    client.app_info().await.unwrap();
    client.app_info().await.unwrap();
    assert_eq!(
        count.load(Ordering::SeqCst),
        1,
        "login must be called exactly once"
    );
}

#[tokio::test]
async fn stale_cookie_triggers_one_re_login() {
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::Arc;
    // First login returns a cookie that the version endpoint rejects; second
    // login returns a cookie it accepts. This validates the one-retry rule (Q6).
    let attempts = Arc::new(AtomicU32::new(0));
    let attempts2 = attempts.clone();
    let app = Router::new()
        .route(
            "/api/v2/auth/login",
            post(move || {
                let a = attempts2.clone();
                async move {
                    let n = a.fetch_add(1, Ordering::SeqCst);
                    // First login: stale cookie. Second login: accepted cookie.
                    let cookie = if n == 0 { "SID=stale" } else { "SID=fresh" };
                    (
                        StatusCode::OK,
                        [(header::SET_COOKIE, format!("{}; Path=/", cookie))],
                        "Ok.",
                    )
                        .into_response()
                }
            }),
        )
        .route(
            "/api/v2/app/version",
            get(|req: Request| async move {
                let cookie = req
                    .headers()
                    .get(header::COOKIE)
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("");
                if cookie.contains("fresh") {
                    "5.0.0".into_response()
                } else {
                    StatusCode::UNAUTHORIZED.into_response()
                }
            }),
        )
        .route("/api/v2/app/webapiVersion", get(|| async { "2.9.0" }));
    let base = serve(app).await;
    let client = client_for(&base);
    client.app_info().await.unwrap();
    // Two logins: initial attempt returns stale; 401 triggers one re-login.
    assert_eq!(attempts.load(Ordering::SeqCst), 2);
}

// ---- version endpoint ------------------------------------------------------

#[tokio::test]
async fn app_info_returns_trimmed_strings() {
    let app = Router::new()
        .route("/api/v2/auth/login", post(ok_login))
        .route("/api/v2/app/version", get(|| async { "  5.0.0\n" }))
        .route("/api/v2/app/webapiVersion", get(|| async { "2.9.0  " }));
    let base = serve(app).await;
    let info = client_for(&base).app_info().await.unwrap();
    assert_eq!(info.version, "5.0.0");
    assert_eq!(info.webapi_version, "2.9.0");
}

// ---- sync/maindata ---------------------------------------------------------

#[tokio::test]
async fn sync_maindata_normalises_hashes() {
    let app = Router::new()
        .route("/api/v2/auth/login", post(ok_login))
        .route(
            "/api/v2/sync/maindata",
            get(|| async {
                (
                    StatusCode::OK,
                    axum::Json(serde_json::json!({
                        "rid": 1,
                        "torrents": {
                            "ABCDEF": {"name": "test", "state": "downloading"}
                        }
                    })),
                )
                    .into_response()
            }),
        );
    let base = serve(app).await;
    let sync = client_for(&base).sync_maindata(0).await.unwrap();
    assert!(
        sync.torrents.contains_key("abcdef"),
        "hash should be lower-cased"
    );
    assert_eq!(sync.rid, 1);
}

// ---- torrents/info ---------------------------------------------------------

#[tokio::test]
async fn torrent_info_returns_the_torrent() {
    let app = Router::new()
        .route("/api/v2/auth/login", post(ok_login))
        .route(
            "/api/v2/torrents/info",
            get(|| async {
                axum::Json(serde_json::json!([
                    {"hash": "abc123", "name": "My Torrent", "state": "downloading"}
                ]))
                .into_response()
            }),
        );
    let base = serve(app).await;
    let torrent = client_for(&base).torrent_info("abc123").await.unwrap();
    assert_eq!(torrent.hash, "abc123");
    assert_eq!(torrent.name, "My Torrent");
}

#[tokio::test]
async fn torrent_info_fills_in_missing_hash() {
    let app = Router::new()
        .route("/api/v2/auth/login", post(ok_login))
        .route(
            "/api/v2/torrents/info",
            get(|| async {
                axum::Json(serde_json::json!([
                    {"name": "My Torrent", "state": "downloading"}
                ]))
                .into_response()
            }),
        );
    let base = serve(app).await;
    let torrent = client_for(&base).torrent_info("DEADBEEF").await.unwrap();
    assert_eq!(torrent.hash, "deadbeef");
}

#[tokio::test]
async fn torrent_info_errors_when_not_found() {
    let app = Router::new()
        .route("/api/v2/auth/login", post(ok_login))
        .route(
            "/api/v2/torrents/info",
            get(|| async { axum::Json(serde_json::json!([])).into_response() }),
        );
    let base = serve(app).await;
    let result = client_for(&base).torrent_info("missing").await;
    assert!(
        matches!(result, Err(ref e) if *e.class() == flasharr_core::domain::ErrorClass::NotFound),
        "expected NotFound, got {result:?}"
    );
}

// ---- pause/resume fallback -------------------------------------------------

#[tokio::test]
async fn pause_falls_back_to_stop_on_404() {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    let stop_called = Arc::new(AtomicBool::new(false));
    let stop_called2 = stop_called.clone();
    let app = Router::new()
        .route("/api/v2/auth/login", post(ok_login))
        .route(
            "/api/v2/torrents/pause",
            post(|| async { StatusCode::NOT_FOUND.into_response() }),
        )
        .route(
            "/api/v2/torrents/stop",
            post(move || {
                let sc = stop_called2.clone();
                async move {
                    sc.store(true, Ordering::SeqCst);
                    StatusCode::OK.into_response()
                }
            }),
        );
    let base = serve(app).await;
    client_for(&base).pause("abc").await.unwrap();
    assert!(
        stop_called.load(Ordering::SeqCst),
        "stop must be called on 404"
    );
}

// ---- sanitize_filename -----------------------------------------------------

#[test]
fn sanitize_strips_path_separators() {
    assert_eq!(
        sanitize_filename("../../evil.torrent"),
        ".._.._evil.torrent"
    );
    assert_eq!(sanitize_filename("ok.torrent"), "ok.torrent");
    assert_eq!(sanitize_filename("no_extension"), "no_extension.torrent");
    assert_eq!(sanitize_filename(""), "flasharr.torrent");
}

// ---- urlencoded ------------------------------------------------------------

#[test]
fn urlencoded_leaves_hex_hashes_unchanged() {
    let hash = "abcdef0123456789abcdef0123456789abcdef01";
    assert_eq!(urlencoded(hash), hash);
}

// ---- torrents/add outcomes (A-M5-3) ----------------------------------------

#[tokio::test]
async fn add_by_url_reports_added_on_success() {
    let app = Router::new()
        .route("/api/v2/auth/login", post(ok_login))
        .route(
            "/api/v2/torrents/add",
            post(|| async { "Ok.".into_response() }),
        );
    let base = serve(app).await;
    let outcome = client_for(&base)
        .add_by_url(
            "magnet:?xt=urn:btih:abc",
            &AddOptions {
                tags: None,
                category: None,
                save_path: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(outcome, AddOutcome::Added);
}

#[tokio::test]
async fn add_by_url_reports_duplicate_on_409() {
    // qBittorrent answers 409 when the hash already exists. That is an outcome
    // for the caller, not a failure: a retried grab must adopt the running
    // download instead of failing the acquisition (A-M5-3).
    let app = Router::new()
        .route("/api/v2/auth/login", post(ok_login))
        .route(
            "/api/v2/torrents/add",
            post(|| async { StatusCode::CONFLICT.into_response() }),
        );
    let base = serve(app).await;
    let outcome = client_for(&base)
        .add_by_url(
            "magnet:?xt=urn:btih:abc",
            &AddOptions {
                tags: None,
                category: None,
                save_path: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(outcome, AddOutcome::Duplicate);
}

#[tokio::test]
async fn add_by_url_still_errors_on_a_server_failure() {
    let app = Router::new()
        .route("/api/v2/auth/login", post(ok_login))
        .route(
            "/api/v2/torrents/add",
            post(|| async { StatusCode::INTERNAL_SERVER_ERROR.into_response() }),
        );
    let base = serve(app).await;
    let err = client_for(&base)
        .add_by_url(
            "magnet:?xt=urn:btih:abc",
            &AddOptions {
                tags: None,
                category: None,
                save_path: None,
            },
        )
        .await
        .unwrap_err();
    assert_eq!(*err.class(), ErrorClass::Unavailable);
}
