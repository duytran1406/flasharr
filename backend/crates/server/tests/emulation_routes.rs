//! Smoke test that the emulation routes are mounted and reachable.

// Clippy's "allowed in tests" setting does not reach the helpers of an
// integration-test crate.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::Arc;

use axum::{
    body::Body,
    http::{Method, Request, StatusCode},
};
use flasharr_core::{
    app::auth::{AuthPorts, AuthService, SessionPolicy},
    domain::Timestamp,
    testing::{FakeClock, InMemorySecretStore, InMemorySessionRepo, InMemoryUserRepo},
};
use flasharr_server::http::{
    auth_adapters::AuthSessions, client::ClientOptions, router, state::AppState, RouterOptions,
};
use tower::ServiceExt;

async fn state() -> (AppState, String) {
    let ports = AuthPorts {
        users: Arc::new(InMemoryUserRepo::new()),
        sessions: Arc::new(InMemorySessionRepo::new()),
        secrets: Arc::new(InMemorySecretStore::new()),
        clock: Arc::new(FakeClock::new(Timestamp(1_000_000))),
    };
    let auth = Arc::new(AuthService::new(ports, SessionPolicy::default()));
    let outcome = auth.setup("admin", "a long enough password").await.unwrap();
    let key = outcome.api_key.expose().to_owned();
    let sessions = Arc::new(AuthSessions(Arc::clone(&auth)));
    (
        AppState::new(sessions, vec!["auth".into()]).with_auth(auth, ClientOptions::default()),
        key,
    )
}

async fn call(state: AppState, method: Method, path: &str, key: Option<&str>) -> StatusCode {
    let mut request = Request::builder().method(method).uri(path);
    if let Some(k) = key {
        request = request.header("X-Api-Key", k);
    }
    let request = request.body(Body::empty()).unwrap();
    let options = RouterOptions {
        static_dir: ".".into(),
        cors_origins: vec![],
    };
    router(state, &options)
        .oneshot(request)
        .await
        .unwrap()
        .status()
}

#[tokio::test]
async fn newznab_caps_is_reachable_at_both_mounts() {
    let (state, key) = state().await;
    let at_newznab = call(
        state.clone(),
        Method::GET,
        &format!("/newznab/api?t=caps&apikey={key}"),
        None,
    )
    .await;
    assert_eq!(at_newznab, StatusCode::OK);
    let at_indexer = call(
        state,
        Method::GET,
        &format!("/api/indexer?t=caps&apikey={key}"),
        None,
    )
    .await;
    assert_eq!(at_indexer, StatusCode::OK);
}

#[tokio::test]
async fn newznab_download_is_reachable() {
    let (state, key) = state().await;
    let status = call(
        state,
        Method::GET,
        &format!("/newznab/api/download?fcode=TEST123&apikey={key}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "the download endpoint is mounted");
}

#[tokio::test]
async fn sabnzbd_addurl_is_reachable() {
    let (state, key) = state().await;
    let status = call(
        state,
        Method::GET,
        &format!("/sabnzbd/api?mode=addurl&name=https://www.fshare.vn/file/TEST&apikey={key}"),
        None,
    )
    .await;
    assert!(
        status == StatusCode::SERVICE_UNAVAILABLE || status.is_success(),
        "addurl is reachable; SERVICE_UNAVAILABLE means no acquisition wiring"
    );
}

#[tokio::test]
async fn emulation_routes_reject_missing_keys() {
    let (state, _) = state().await;
    assert_eq!(
        call(state.clone(), Method::GET, "/newznab/api?t=caps", None).await,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        call(state.clone(), Method::GET, "/api/indexer?t=caps", None).await,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        call(state, Method::GET, "/sabnzbd/api?mode=queue", None).await,
        StatusCode::UNAUTHORIZED
    );
}
