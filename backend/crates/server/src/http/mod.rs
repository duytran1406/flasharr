//! The HTTP surface of the server: the API under `/api` and the frontend build
//! for every other path.

pub mod auth_adapters;
pub mod auth_layer;
pub mod client;
pub mod dto;
pub mod error;
pub mod extract;
pub mod proxy_auth;
pub mod routes;
pub mod session_cookie;
pub mod state;
pub mod static_files;
pub mod ws;

use std::path::PathBuf;

use axum::{
    http::{header, HeaderName, HeaderValue, Method, StatusCode},
    middleware,
    response::{IntoResponse, Response},
    routing::any,
    Router,
};
use tower_http::{
    cors::{AllowOrigin, CorsLayer},
    trace::TraceLayer,
};

use crate::emulation;

use self::{
    auth_layer::{is_public, require_session},
    error::{ApiError, ErrorCode},
    routes::RouteEntry,
    state::AppState,
};

/// What the full router needs besides the state.
#[derive(Debug, Clone)]
pub struct RouterOptions {
    /// Directory of the frontend build.
    pub static_dir: PathBuf,
    /// Origins allowed to call the API cross-site; empty means no CORS headers.
    pub cors_origins: Vec<String>,
}

/// The whole application: API, frontend, CORS when configured, request tracing.
pub fn router(state: AppState, options: &RouterOptions) -> Router {
    let mut app = newznab_router(state.clone())
        .merge(sabnzbd_router(state.clone()))
        .merge(library_hook_router(state.clone()))
        .merge(api_router(state))
        .fallback_service(static_files::frontend(&options.static_dir));
    if let Some(cors) = cors_layer(&options.cors_origins) {
        app = app.layer(cors);
    }
    // Emulation keys are often query parameters; never include the query in spans.
    app.layer(TraceLayer::new_for_http().make_span_with(|request: &axum::http::Request<_>| {
        tracing::info_span!("http_request", method = %request.method(), path = %request.uri().path())
    }))
}

/// Every API route entry mounted by [`api_router`], including M10
/// `GET /api/auth/config`.
pub fn api_entries() -> Vec<RouteEntry> {
    let mut entries = routes::table();
    entries.push(routes::entry(
        routes::Verb::Get,
        "/api/auth/config",
        routes::auth::auth_config,
    ));
    entries
}

/// The API routes of [`api_entries`], with the session check applied to every
/// route that is not public.
pub fn api_router(state: AppState) -> Router {
    build_api(state, api_entries())
}

/// The emulation routers: Newznab at `/newznab/api` and `/api/indexer`,
/// SABnzbd at `/sabnzbd`.
///
/// These use their own API-key checks (E3) and must NOT go through
/// `require_session`, so `built_api` merges them into the public side before
/// its `/api/*rest` catch-all is added.
fn newznab_router(state: AppState) -> Router {
    use axum::routing::get;

    // One handler set, mounted twice (E1).
    let newznab = Router::<AppState>::new()
        .route("/", get(emulation::newznab::live_get))
        .route("/download", get(emulation::newznab::live_download));

    Router::<AppState>::new()
        .nest("/newznab/api", newznab.clone())
        .nest("/api/indexer", newznab)
        .with_state(state)
}

/// SABnzbd at `/sabnzbd` (E2), outside the session check like the Newznab mounts.
fn sabnzbd_router(state: AppState) -> Router {
    Router::<AppState>::new()
        .nest("/sabnzbd", emulation::sabnzbd::live_router())
        .with_state(state)
}

/// The library webhook (E58), reachable by Sonarr/Radarr without a session.
fn library_hook_router(state: AppState) -> Router {
    use axum::routing::post;

    Router::<AppState>::new()
        .route("/api/hooks/library", post(routes::library::library_hook))
        .with_state(state)
}

/// Builds the API from any list of entries. Public routes are taken from
/// [`auth_layer::PUBLIC_ROUTES`]; every other route requires a session.
pub fn build_api(state: AppState, entries: Vec<RouteEntry>) -> Router {
    let mut public = Router::new();
    let mut protected = Router::new();
    let mut has_protected = false;
    for route in entries {
        if is_public(route.verb, route.path) {
            public = public.route(route.path, route.handler);
        } else {
            protected = protected.route(route.path, route.handler);
            has_protected = true;
        }
    }
    if has_protected {
        protected = protected.route_layer(middleware::from_fn_with_state(
            state.clone(),
            require_session,
        ));
    }
    public
        .merge(protected)
        .route("/api", any(api_not_found))
        .route("/api/", any(api_not_found))
        .route("/api/*rest", any(api_not_found))
        .layer(middleware::map_response(method_not_allowed_as_json))
        .with_state(state)
}

async fn api_not_found() -> ApiError {
    ApiError::not_found("There is no API endpoint at this path.")
}

/// axum answers a wrong method with an empty 405; give it the error shape and
/// keep the `Allow` header.
async fn method_not_allowed_as_json(response: Response) -> Response {
    if response.status() != StatusCode::METHOD_NOT_ALLOWED {
        return response;
    }
    let allow = response.headers().get(header::ALLOW).cloned();
    let mut replaced = ApiError::new(
        ErrorCode::MethodNotAllowed,
        "This endpoint does not accept that method.",
    )
    .into_response();
    if let Some(allow) = allow {
        replaced.headers_mut().insert(header::ALLOW, allow);
    }
    replaced
}

fn cors_layer(origins: &[String]) -> Option<CorsLayer> {
    let allowed: Vec<HeaderValue> = origins
        .iter()
        .filter_map(|origin| HeaderValue::from_str(origin).ok())
        .collect();
    if allowed.is_empty() {
        return None;
    }
    Some(
        CorsLayer::new()
            .allow_origin(AllowOrigin::list(allowed))
            .allow_credentials(true)
            .allow_methods([
                Method::GET,
                Method::POST,
                Method::PUT,
                Method::PATCH,
                Method::DELETE,
            ])
            .allow_headers([
                header::CONTENT_TYPE,
                header::AUTHORIZATION,
                HeaderName::from_static("x-api-key"),
            ]),
    )
}

#[cfg(test)]
mod tests {
    use std::{fs, path::Path};

    use axum::{
        body::{to_bytes, Body},
        http::Request,
    };
    use tower::ServiceExt;

    use super::*;
    use crate::http::routes::testing;

    fn options(static_dir: &Path, cors: &[&str]) -> RouterOptions {
        RouterOptions {
            static_dir: static_dir.to_path_buf(),
            cors_origins: cors.iter().map(|origin| (*origin).to_owned()).collect(),
        }
    }

    fn temp_static_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("flasharr-http-{name}-{}", std::process::id()));
        fs::create_dir_all(dir.join("_app")).unwrap();
        fs::write(dir.join("index.html"), "<html>app</html>").unwrap();
        fs::write(dir.join("_app/app.js"), "console.log(1)").unwrap();
        dir
    }

    async fn get(
        app: Router,
        path: &str,
        origin: Option<&str>,
    ) -> (StatusCode, Option<String>, Option<String>, String) {
        let mut request = Request::get(path).body(Body::empty()).unwrap();
        if let Some(origin) = origin {
            request
                .headers_mut()
                .insert(header::ORIGIN, HeaderValue::from_str(origin).unwrap());
        }
        let response = app.oneshot(request).await.unwrap();
        let status = response.status();
        let header_text = |name| {
            response
                .headers()
                .get(name)
                .and_then(|v: &HeaderValue| v.to_str().ok())
                .map(str::to_owned)
        };
        let content_type = header_text(header::CONTENT_TYPE);
        let allow_origin = header_text(header::ACCESS_CONTROL_ALLOW_ORIGIN);
        let bytes = to_bytes(response.into_body(), 1024 * 1024).await.unwrap();
        (
            status,
            content_type,
            allow_origin,
            String::from_utf8_lossy(&bytes).into_owned(),
        )
    }

    #[tokio::test]
    async fn app_routes_get_index_html_and_assets_are_served() {
        let dir = temp_static_dir("spa");
        let app = || router(testing::state(), &options(&dir, &[]));
        let (status, kind, _, body) = get(app(), "/some/app/route", None).await;
        assert_eq!(status, StatusCode::OK);
        assert!(kind.is_some_and(|kind| kind.starts_with("text/html")));
        assert_eq!(body, "<html>app</html>");
        let (status, _, _, body) = get(app(), "/_app/app.js", None).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body, "console.log(1)");
        fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn unknown_api_paths_never_fall_through_to_the_frontend() {
        let dir = temp_static_dir("api404");
        let (status, kind, _, body) = get(
            router(testing::state(), &options(&dir, &[])),
            "/api/nope",
            None,
        )
        .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert!(kind.is_some_and(|kind| kind.starts_with("application/json")));
        assert!(body.contains("\"not_found\""), "{body}");
        fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn cors_headers_appear_only_for_configured_origins() {
        let dir = temp_static_dir("cors");
        let none = router(testing::state(), &options(&dir, &[]));
        let (_, _, allow, _) = get(none, "/api/health", Some("https://a.example")).await;
        assert_eq!(allow, None);
        let some = || router(testing::state(), &options(&dir, &["https://a.example"]));
        let (_, _, allow, _) = get(some(), "/api/health", Some("https://a.example")).await;
        assert_eq!(allow.as_deref(), Some("https://a.example"));
        let (_, _, allow, _) = get(some(), "/api/health", Some("https://evil.example")).await;
        assert_eq!(allow, None);
        fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn emulation_routes_are_mounted_and_never_ask_for_a_session() {
        let dir = temp_static_dir("emulation");
        let app = || router(testing::state(), &options(&dir, &[]));
        // Both Newznab mounts answer with Newznab error XML, not the API's
        // `session_required`, proving they sit outside `require_session` (E1).
        for path in [
            "/newznab/api?t=caps",
            "/api/indexer?t=caps",
            "/newznab/api/download?fcode=ABC",
        ] {
            let (status, kind, _, body) = get(app(), path, None).await;
            assert_eq!(status, StatusCode::UNAUTHORIZED, "{path}");
            assert!(
                kind.as_deref()
                    .is_some_and(|kind| kind.starts_with("application/xml")),
                "{path}: {kind:?}"
            );
            assert!(body.contains("<error"), "{path}: {body}");
            assert!(!body.contains("session_required"), "{path}: {body}");
        }
        // The SABnzbd side answers in JSON, also unauthenticated.
        let (status, kind, _, body) = get(app(), "/sabnzbd/api?mode=version", None).await;
        eprintln!(
            "DBG sabnzbd status={:?} kind={:?} body={:?}",
            status, kind, body
        );
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        fs::remove_dir_all(dir).unwrap();
    }
}
