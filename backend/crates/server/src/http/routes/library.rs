//! `POST /api/hooks/library`: the webhook a library manager calls after an import.
//!
//! Sonarr and Radarr do not know Flasharr's acquisition ids, so the request cannot
//! name one. It only asks for the pending imports to be checked now instead of at
//! the next timer (spec `placement-import.md` rule 42). It never changes state
//! itself: the import service decides the outcome from the manager's answer.
//!
//! Authenticated with the same API key as the emulation routes, so a stranger
//! cannot make the server poll on demand.

use axum::{
    extract::{Request, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use tracing::debug;

use crate::http::{
    auth_adapters::api_key_from, error::ApiError, error::ErrorCode, state::AppState,
};

/// Asks every running import to poll immediately.
pub async fn library_hook(State(state): State<AppState>, request: Request) -> Response {
    let candidate = api_key_from(request.headers(), request.uri().query());
    let accepted = match (state.auth.as_ref(), candidate) {
        (Some(auth), Some(candidate)) => {
            auth.check_api_key(&candidate)
                .await
                .unwrap_or_else(|error| {
                    tracing::warn!(%error, "API key check failed");
                    false
                })
        }
        _ => false,
    };
    if !accepted {
        return ApiError::new(ErrorCode::AuthFailed, "A valid API key is required.")
            .into_response();
    }
    let Ok(acquisitions) = state.acquisitions() else {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    };
    let fired = acquisitions.supervisor().confirm_pending_imports();
    debug!(
        imports = fired,
        "a library manager asked for its imports to be checked"
    );
    StatusCode::NO_CONTENT.into_response()
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use axum::{
        body::Body,
        http::{Method, Request, StatusCode},
        routing::post,
        Router,
    };
    use flasharr_core::{
        app::auth::{AuthPorts, AuthService, SessionPolicy},
        domain::Timestamp,
        testing::{FakeClock, InMemorySecretStore, InMemorySessionRepo, InMemoryUserRepo},
    };
    use tower::ServiceExt;

    use super::*;
    use crate::http::{auth_adapters::AuthSessions, client::ClientOptions, state::AppState};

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

    async fn call(state: AppState, api_key: Option<&str>) -> StatusCode {
        let router = Router::new()
            .route("/api/hooks/library", post(library_hook))
            .with_state(state);
        let mut request = Request::builder()
            .method(Method::POST)
            .uri("/api/hooks/library");
        if let Some(key) = api_key {
            request = request.header("X-Api-Key", key);
        }
        let request = request.body(Body::empty()).unwrap();
        router.oneshot(request).await.unwrap().status()
    }

    #[tokio::test]
    async fn the_hook_requires_the_api_key() {
        let (state, key) = state().await;
        assert_eq!(
            call(state.clone(), Some(&key)).await,
            StatusCode::SERVICE_UNAVAILABLE,
            "the key is accepted; this build has no acquisitions wired"
        );
        assert_eq!(
            call(state.clone(), Some("flasharr_wrong")).await,
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(call(state, None).await, StatusCode::UNAUTHORIZED);
    }
}
