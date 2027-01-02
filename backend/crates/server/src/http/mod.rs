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
    let mut app = api_router(state).fallback_service(static_files::frontend(&options.static_dir));
    if let Some(cors) = cors_layer(&options.cors_origins) {
        app = app.layer(cors);
    }
    // Never include query strings in request spans so tokens/parameters stay private.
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

/// Builds the API from any list of entries. Public routes are taken from
/// [`auth_layer::PUBLIC_ROUTES`]; every other route requires a session.
pub fn build_api(state: AppState, entries: Vec<RouteEntry>) -> Router {
    let mut public = Router::new();
    let mut protected = Router::new();
    let mut bazarr = Router::new();
    let mut has_bazarr = false;
    let mut has_protected = false;
    for route in entries {
        if is_public(route.verb, route.path) {
            public = public.route(route.path, route.handler);
        } else if route.verb == routes::Verb::Get
            && routes::bazarr_catalog::is_catalog_path(route.path)
        {
            bazarr = bazarr.route(route.path, route.handler);
            has_bazarr = true;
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
    if has_bazarr {
        bazarr = bazarr.route_layer(middleware::from_fn_with_state(
            state.clone(),
            routes::bazarr_catalog::require_catalog_key,
        ));
    }
    public
        .merge(protected)
        .merge(bazarr)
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
        fs::create_dir_all(dir.join("_app/immutable")).unwrap();
        fs::write(dir.join("_app/immutable/chunk.123.js"), "export{}").unwrap();
        let app = || router(testing::state(), &options(&dir, &[]));

        let spa_resp = app()
            .oneshot(
                Request::builder()
                    .uri("/some/app/route")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(spa_resp.status(), StatusCode::OK);
        assert_eq!(
            spa_resp
                .headers()
                .get(header::CACHE_CONTROL)
                .and_then(|v| v.to_str().ok()),
            Some("no-cache, no-store, must-revalidate")
        );
        assert!(spa_resp
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|kind| kind.starts_with("text/html")));
        let body = to_bytes(spa_resp.into_body(), 1024 * 1024).await.unwrap();
        assert_eq!(String::from_utf8_lossy(&body), "<html>app</html>");

        let imm_resp = app()
            .oneshot(
                Request::builder()
                    .uri("/_app/immutable/chunk.123.js")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(imm_resp.status(), StatusCode::OK);
        assert_eq!(
            imm_resp
                .headers()
                .get(header::CACHE_CONTROL)
                .and_then(|v| v.to_str().ok()),
            Some("public, max-age=31536000, immutable")
        );

        let (status, _, _, body) = get(app(), "/_app/app.js", None).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body, "console.log(1)");
        fs::remove_dir_all(dir).unwrap();
    }

    /// Opt-in release check: use the exact assembled frontend tree, not fixtures.
    #[tokio::test]
    #[ignore = "requires FLASHARR_TEST_STATIC_DIR pointing to a frontend build"]
    async fn built_frontend_modules_have_javascript_mime_through_full_router() {
        let dir = PathBuf::from(std::env::var("FLASHARR_TEST_STATIC_DIR").unwrap());
        let app = router(testing::state(), &options(&dir, &[]));
        let mut pending = vec![dir.join("_app")];
        let mut checked = 0;
        while let Some(folder) = pending.pop() {
            for entry in fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    pending.push(path);
                } else if path.extension().is_some_and(|ext| ext == "js") {
                    let uri = format!("/{}", path.strip_prefix(&dir).unwrap().to_str().unwrap());
                    let (status, kind, _, body) = get(app.clone(), &uri, None).await;
                    assert_eq!(status, StatusCode::OK, "{uri}");
                    assert!(
                        kind.is_some_and(|kind| kind.contains("javascript")),
                        "{uri}"
                    );
                    assert!(!body.starts_with("<!doctype html>"), "{uri}");
                    checked += 1;
                }
            }
        }
        assert!(checked > 0, "no built modules checked");
        eprintln!("checked {checked} real frontend JavaScript modules");
        for uri in ["/settings", "/settings?tab=sources"] {
            let (status, kind, _, body) = get(app.clone(), uri, None).await;
            assert_eq!(status, StatusCode::OK);
            assert!(kind.is_some_and(|kind| kind.starts_with("text/html")));
            assert!(body.contains("_app/immutable/"));
        }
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
    async fn deleted_emulation_and_library_hook_routes_are_not_unauthenticated_backdoors() {
        let dir = temp_static_dir("no-emulation");
        let app = || router(testing::state(), &options(&dir, &[]));

        // `/api/hooks/library` and `/api/indexer` are gone and return 404 JSON.
        let hook_req = Request::builder()
            .method(Method::POST)
            .uri("/api/hooks/library")
            .header("x-api-key", "any-key")
            .body(Body::empty())
            .unwrap();
        let hook_resp = app().oneshot(hook_req).await.unwrap();
        assert_eq!(hook_resp.status(), StatusCode::NOT_FOUND);
        assert!(hook_resp
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|ct| ct.starts_with("application/json")));
        let hook_body =
            String::from_utf8_lossy(&to_bytes(hook_resp.into_body(), 65_536).await.unwrap())
                .into_owned();
        assert!(hook_body.contains("\"not_found\""), "{hook_body}");

        let (idx_status, idx_kind, _, idx_body) = get(app(), "/api/indexer?t=caps", None).await;
        assert_eq!(idx_status, StatusCode::NOT_FOUND);
        assert!(idx_kind
            .as_deref()
            .is_some_and(|ct| ct.starts_with("application/json")));
        assert!(idx_body.contains("\"not_found\""), "{idx_body}");

        // `/newznab/*` and `/sabnzbd/*` no longer expose unauthenticated XML/JSON endpoints.
        for path in [
            "/newznab/api?t=caps",
            "/newznab/api/download?fcode=ABC",
            "/sabnzbd/api?mode=version",
        ] {
            let (status, kind, _, body) = get(app(), path, None).await;
            assert_eq!(status, StatusCode::OK, "{path}");
            assert!(
                kind.as_deref()
                    .is_some_and(|ct| ct.starts_with("text/html")),
                "{path}: {kind:?}"
            );
            assert!(
                !body.contains("<error") && !body.contains("<caps"),
                "{path}: {body}"
            );
            assert_eq!(body, "<html>app</html>");
        }
        fs::remove_dir_all(dir).unwrap();
    }
}
