//! Session check for every route that is not public.
//!
//! The router puts each route either behind [`require_session`] or not, by looking
//! it up in [`PUBLIC_ROUTES`]. That list is the only place a route is made public;
//! the router-walk test in `routes` fails if a route answers without a session and
//! is not on it.

use async_trait::async_trait;
use axum::{
    extract::{Request, State},
    http::{header, HeaderMap, Method},
    middleware::Next,
    response::{IntoResponse, Response},
};
use flasharr_core::ports::UserRole;

use super::{
    error::ApiError,
    proxy_auth::{extract_api_key_header, request_peer_ip, ProxyAuthenticatedUser, OWNER_USER_ID},
    routes::Verb,
    state::AppState,
};

/// Name of the session cookie.
pub const SESSION_COOKIE: &str = "flasharr_session";

/// Domain-separation label for the read-only `.ics` calendar feed token (ADR 0020 P0.5).
pub const CALENDAR_ICS_PURPOSE: &str = "calendar-ics-v1";

/// Routes that answer without a session. Keep this list short and reviewed.
///
/// The setup routes are public by exact method and path; `POST /api/setup` refuses
/// to act once a user exists (decided by the user count, never by the path).
/// Do not add path prefixes or suffixes.
pub const PUBLIC_ROUTES: &[(Verb, &str)] = &[
    (Verb::Get, "/api/health"),
    (Verb::Get, "/api/capabilities"),
    (Verb::Post, "/api/auth/login"),
    (Verb::Get, "/api/setup/status"),
    (Verb::Post, "/api/setup"),
];

/// True when the route answers without a session.
pub fn is_public(verb: Verb, path: &str) -> bool {
    PUBLIC_ROUTES
        .iter()
        .any(|(public_verb, public_path)| *public_verb == verb && *public_path == path)
}

/// The logged-in user, placed in the request extensions by [`require_session`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SessionUser {
    pub user_id: i64,
    pub role: UserRole,
}

/// Exact server-side allowlist for read-only viewer accounts.
///
/// Viewers may browse Dashboard, Library, Discover, Calendar, Downloads, Library Ops,
/// and Dubbing readouts, and may start/cancel Smart Search sessions without grabbing.
/// Sensitive read routes (settings, plugins, API key, users, auth config, logs,
/// dubbing config/runtime settings, arr settings, catalog sources) and all other
/// mutating verbs are rejected with `403 Forbidden`.
pub fn is_viewer_allowed(method: &Method, path: &str) -> bool {
    match *method {
        Method::GET | Method::HEAD => !is_viewer_denied_read_path(path),
        Method::POST => {
            path == "/api/auth/logout"
                || path == "/api/searches"
                || path == "/api/dubbing/probe-status"
        }
        Method::DELETE => path
            .strip_prefix("/api/searches/")
            .is_some_and(|rest| !rest.is_empty() && !rest.contains('/')),
        _ => false,
    }
}

fn is_viewer_denied_read_path(path: &str) -> bool {
    const DENIED_PREFIXES: &[&str] = &[
        "/api/settings",
        "/api/plugins",
        "/api/plugin-instances",
        "/api/auth/api-key",
        "/api/auth/users",
        "/api/auth/config",
        "/api/system/logs",
        "/api/dubbing/config",
        "/api/dubbing/settings",
        "/api/dubbing/runtime-settings",
        "/api/dubbing/series-policies",
        "/api/arr/settings",
        "/api/catalog/sources",
    ];
    DENIED_PREFIXES
        .iter()
        .any(|prefix| path == *prefix || path.starts_with(&format!("{prefix}/")))
}

/// Checks a session token. The auth service implements it in task M1-5.
#[async_trait]
pub trait SessionValidator: Send + Sync {
    /// The user the token belongs to, or `None` if it is unknown or expired.
    async fn validate(&self, token: &str) -> Option<SessionUser>;
}

/// The validator used until the auth service exists: every session is rejected.
#[derive(Debug, Clone, Copy, Default)]
pub struct RejectAllSessions;

#[async_trait]
impl SessionValidator for RejectAllSessions {
    async fn validate(&self, _token: &str) -> Option<SessionUser> {
        None
    }
}

/// Middleware: answers `401 session_required` unless the request authenticates
/// under the active [`super::proxy_auth::AuthMode`] (`builtin`, `trusted_proxy`,
/// or `hybrid`), and otherwise passes the [`SessionUser`] to the handler.
pub async fn require_session(
    State(state): State<AppState>,
    mut request: Request,
    next: Next,
) -> Response {
    let mode = state.proxy_auth.auth_mode();
    let peer = request_peer_ip(&request);

    if let Some(proxy_id) = state
        .proxy_auth
        .authenticate_proxy_header(peer, request.headers())
    {
        request.extensions_mut().insert(proxy_id.user);
        request.extensions_mut().insert(ProxyAuthenticatedUser {
            username: proxy_id.username,
        });
        return next.run(request).await;
    }

    if mode.accepts_local_session() {
        if let Some(user) = validate_session_cookie(&state, request.headers()).await {
            if user.role.is_viewer() && !is_viewer_allowed(request.method(), request.uri().path()) {
                return ApiError::forbidden("View-only account cannot perform this action.")
                    .into_response();
            }
            request.extensions_mut().insert(user);
            return next.run(request).await;
        }
    }

    if mode.accepts_api_key() {
        if let Some(user) = validate_header_api_key(&state, request.headers()).await {
            request.extensions_mut().insert(user);
            return next.run(request).await;
        }
    }

    // ADR 0020 P0.5: Scoped read-only HMAC token accepted ONLY on `GET /api/discovery/calendar.ics`.
    // General API keys in query strings remain rejected everywhere (`B-SEC-09`), and
    // calling `/api/discovery/calendar.ics` without a session or valid scoped HMAC returns `401`.
    if request.method() == axum::http::Method::GET
        && request.uri().path() == "/api/discovery/calendar.ics"
        && validate_scoped_calendar_token(&state, request.uri().query())
    {
        request.extensions_mut().insert(SessionUser {
            user_id: OWNER_USER_ID,
            role: UserRole::Viewer,
        });
        return next.run(request).await;
    }

    ApiError::session_required().into_response()
}

fn validate_scoped_calendar_token(state: &AppState, raw_query: Option<&str>) -> bool {
    let Some(secret_key) = state.secret_key.as_ref() else {
        return false;
    };
    let Some(query) = raw_query else {
        return false;
    };
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            if k == "token" && !v.is_empty() {
                return secret_key.verify_scoped_token(CALENDAR_ICS_PURPOSE, v);
            }
        }
    }
    false
}

async fn validate_session_cookie(state: &AppState, headers: &HeaderMap) -> Option<SessionUser> {
    let token = session_token(headers)?;
    state.sessions.validate(token).await
}

async fn validate_header_api_key(state: &AppState, headers: &HeaderMap) -> Option<SessionUser> {
    let auth = state.auth.as_ref()?;
    let candidate = extract_api_key_header(headers)?;
    match auth.check_api_key(candidate).await {
        Ok(true) => Some(SessionUser {
            user_id: OWNER_USER_ID,
            role: UserRole::Admin,
        }),
        Ok(false) => None,
        Err(error) => {
            tracing::warn!(%error, "API key check failed");
            None
        }
    }
}

/// The value of the session cookie, from any `Cookie` header.
pub fn session_token(headers: &HeaderMap) -> Option<&str> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(name, value)| *name == SESSION_COOKIE && !value.is_empty())
        .map(|(_, value)| value)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use axum::{
        body::{to_bytes, Body},
        http::{HeaderValue, Request as HttpRequest, StatusCode},
        middleware,
        routing::get,
        Extension, Router,
    };
    use tower::ServiceExt;

    use super::*;

    struct AcceptToken(&'static str);

    #[async_trait]
    impl SessionValidator for AcceptToken {
        async fn validate(&self, token: &str) -> Option<SessionUser> {
            (token == self.0).then_some(SessionUser {
                user_id: 7,
                role: UserRole::Admin,
            })
        }
    }

    fn app(validator: Arc<dyn SessionValidator>) -> Router {
        let state = AppState::new(validator, Vec::new());
        Router::new()
            .route(
                "/private",
                get(|Extension(user): Extension<SessionUser>| async move {
                    user.user_id.to_string()
                }),
            )
            .route_layer(middleware::from_fn_with_state(state.clone(), require_session))
            .with_state(state)
    }

    async fn call(
        validator: Arc<dyn SessionValidator>,
        cookie: Option<&str>,
    ) -> (StatusCode, String) {
        let mut request = HttpRequest::get("/private").body(Body::empty()).unwrap();
        if let Some(cookie) = cookie {
            let value = HeaderValue::from_str(cookie).unwrap();
            request.headers_mut().insert(header::COOKIE, value);
        }
        let response = app(validator).oneshot(request).await.unwrap();
        let status = response.status();
        let body = to_bytes(response.into_body(), 64 * 1024).await.unwrap();
        (status, String::from_utf8(body.to_vec()).unwrap())
    }

    #[tokio::test]
    async fn a_valid_session_reaches_the_handler_with_its_user() {
        let validator = Arc::new(AcceptToken("good"));
        let (status, body) = call(validator, Some("theme=dark; flasharr_session=good")).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body, "7");
    }

    #[tokio::test]
    async fn no_cookie_a_wrong_token_or_an_empty_value_is_401_session_required() {
        for cookie in [
            None,
            Some("flasharr_session=bad"),
            Some("flasharr_session="),
            Some("other=good"),
        ] {
            let (status, body) = call(Arc::new(AcceptToken("good")), cookie).await;
            assert_eq!(status, StatusCode::UNAUTHORIZED, "{cookie:?}");
            assert!(body.contains("\"session_required\""), "{body}");
        }
    }

    #[tokio::test]
    async fn the_placeholder_validator_rejects_everything() {
        let (status, _) = call(Arc::new(RejectAllSessions), Some("flasharr_session=x")).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }

    #[test]
    fn the_public_list_is_exact_by_method_and_path() {
        assert!(is_public(Verb::Get, "/api/health"));
        assert!(!is_public(Verb::Post, "/api/health"));
        assert!(!is_public(Verb::Get, "/api/health/"));
        assert!(!is_public(Verb::Get, "/api/healthz"));
    }

    #[test]
    fn viewer_policy_allows_library_reads_and_smart_search_preview_only() {
        assert!(is_viewer_allowed(&Method::GET, "/api/library/movies"));
        assert!(is_viewer_allowed(&Method::GET, "/api/acquisitions"));
        assert!(is_viewer_allowed(&Method::GET, "/api/dubbing/batches"));
        assert!(is_viewer_allowed(&Method::GET, "/api/searches/abc"));
        assert!(is_viewer_allowed(&Method::GET, "/api/searches/abc/verdicts"));
        assert!(is_viewer_allowed(&Method::POST, "/api/searches"));
        assert!(is_viewer_allowed(&Method::POST, "/api/dubbing/probe-status"));
        assert!(is_viewer_allowed(&Method::DELETE, "/api/searches/abc"));
        assert!(is_viewer_allowed(&Method::POST, "/api/auth/logout"));

        assert!(!is_viewer_allowed(&Method::POST, "/api/searches/abc/grab"));
        assert!(!is_viewer_allowed(&Method::POST, "/api/acquisitions"));
        assert!(!is_viewer_allowed(&Method::DELETE, "/api/acquisitions/abc"));
        assert!(!is_viewer_allowed(&Method::DELETE, "/api/searches/abc/extra"));
        assert!(!is_viewer_allowed(&Method::PUT, "/api/settings/general"));
        assert!(!is_viewer_allowed(&Method::PUT, "/api/auth/password"));
        assert!(!is_viewer_allowed(&Method::GET, "/api/settings/general"));
        assert!(!is_viewer_allowed(&Method::GET, "/api/plugins"));
        assert!(!is_viewer_allowed(&Method::GET, "/api/plugin-instances"));
        assert!(!is_viewer_allowed(&Method::GET, "/api/auth/api-key"));
        assert!(!is_viewer_allowed(&Method::GET, "/api/auth/users"));
        assert!(!is_viewer_allowed(&Method::GET, "/api/auth/config"));
        assert!(!is_viewer_allowed(&Method::GET, "/api/system/logs"));
        assert!(!is_viewer_allowed(&Method::GET, "/api/dubbing/config"));
        assert!(!is_viewer_allowed(&Method::GET, "/api/dubbing/settings"));
        assert!(!is_viewer_allowed(&Method::GET, "/api/dubbing/runtime-settings"));
        assert!(!is_viewer_allowed(&Method::GET, "/api/arr/settings"));
        assert!(!is_viewer_allowed(&Method::GET, "/api/catalog/sources"));
    }
}
