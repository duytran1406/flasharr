//! The frontend build, served for every path that is not an API route.

use std::path::Path;

use axum::{
    extract::Request,
    http::{header, HeaderValue},
    middleware::{self, Next},
    response::Response,
    Router,
};
use tower_http::services::{ServeDir, ServeFile};

const IMMUTABLE_CACHE: HeaderValue =
    HeaderValue::from_static("public, max-age=31536000, immutable");
const NO_CACHE: HeaderValue = HeaderValue::from_static("no-cache, no-store, must-revalidate");
const PRAGMA_NO_CACHE: HeaderValue = HeaderValue::from_static("no-cache");

/// Serves files from `dir`, and `dir/index.html` for any path that is not a file,
/// so the single-page app's own routes load. API paths never reach this service:
/// the API router answers every `/api` path itself (see `http::build_api`).
///
/// Content-hashed bundles under `/_app/immutable/` are marked `immutable`; the SPA
/// HTML shell and non-hashed entrypoints send `no-cache, no-store, must-revalidate`
/// so browsers never keep a stale `index.html` across deployments.
pub fn frontend(dir: &Path) -> Router {
    let serve = ServeDir::new(dir)
        .append_index_html_on_directories(true)
        .fallback(ServeFile::new(dir.join("index.html")));

    Router::new()
        .fallback_service(serve)
        .layer(middleware::from_fn(apply_spa_cache_headers))
}

async fn apply_spa_cache_headers(request: Request, next: Next) -> Response {
    let is_immutable = request.uri().path().starts_with("/_app/immutable/");
    let mut response = next.run(request).await;
    if is_immutable {
        response
            .headers_mut()
            .insert(header::CACHE_CONTROL, IMMUTABLE_CACHE);
    } else {
        response
            .headers_mut()
            .insert(header::CACHE_CONTROL, NO_CACHE);
        response
            .headers_mut()
            .insert(header::PRAGMA, PRAGMA_NO_CACHE);
    }
    response
}
