//! Connects the auth service to the HTTP layer: the session validator used by
//! [`super::auth_layer::require_session`], and the API key check for the
//! Sonarr/Radarr emulation routes (wired in M5).

use std::sync::Arc;

use async_trait::async_trait;
use axum::{
    extract::{Request, State},
    http::HeaderMap,
    middleware::Next,
    response::{IntoResponse, Response},
};
use flasharr_core::app::auth::AuthService;

use super::{
    auth_layer::{SessionUser, SessionValidator},
    error::{ApiError, ErrorCode},
    state::AppState,
};

/// Validates session cookies with the auth service.
pub struct AuthSessions(pub Arc<AuthService>);

#[async_trait]
impl SessionValidator for AuthSessions {
    async fn validate(&self, token: &str) -> Option<SessionUser> {
        match self.0.validate(token).await {
            Ok(user) => user.map(|(user_id, role)| SessionUser { user_id, role }),
            Err(error) => {
                tracing::warn!(%error, "session check failed; treating the session as absent");
                None
            }
        }
    }
}

/// The API key a request carries: the `X-Api-Key` header, else the `apikey`
/// query parameter, which Sonarr and Radarr use. Never logged.
pub fn api_key_from(headers: &HeaderMap, query: Option<&str>) -> Option<String> {
    let header = headers
        .get("x-api-key")
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|value| !value.is_empty());
    if let Some(header) = header {
        return Some(header.to_owned());
    }
    query?
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .find(|(name, _)| name.eq_ignore_ascii_case("apikey"))
        .map(|(_, value)| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

/// Middleware for the emulation routes only: requires the API key. Every other
/// route requires a session and never accepts the key (B-SEC-09).
pub async fn require_api_key(
    State(state): State<AppState>,
    request: Request,
    next: Next,
) -> Response {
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
    if accepted {
        next.run(request).await
    } else {
        ApiError::new(ErrorCode::AuthFailed, "A valid API key is required.").into_response()
    }
}

#[cfg(test)]
mod tests {
    use axum::http::HeaderValue;

    use super::*;

    #[test]
    fn the_header_wins_and_the_query_parameter_is_the_fallback() {
        let mut headers = HeaderMap::new();
        assert_eq!(
            api_key_from(&headers, Some("t=search&apikey=abc")),
            Some("abc".into())
        );
        assert_eq!(
            api_key_from(&headers, Some("APIKEY=abc")),
            Some("abc".into())
        );
        assert_eq!(api_key_from(&headers, Some("apikey=")), None);
        assert_eq!(api_key_from(&headers, None), None);
        headers.insert("x-api-key", HeaderValue::from_static("from-header"));
        assert_eq!(
            api_key_from(&headers, Some("apikey=abc")),
            Some("from-header".into())
        );
    }
}
