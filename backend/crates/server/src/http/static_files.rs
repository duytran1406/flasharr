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
/// Missing build assets return 404, never the SPA shell. Only successful hashed
/// bundles under `/_app/immutable/` receive immutable caching. The HTML shell and
/// non-hashed entrypoints send `no-cache, no-store, must-revalidate`
/// so browsers never keep a stale `index.html` across deployments.
pub fn frontend(dir: &Path) -> Router {
    let serve = ServeDir::new(dir)
        .append_index_html_on_directories(true)
        .fallback(ServeFile::new(dir.join("index.html")));

    Router::new()
        .nest_service("/_app", ServeDir::new(dir.join("_app")))
        .fallback_service(serve)
        .layer(middleware::from_fn(apply_spa_cache_headers))
}

async fn apply_spa_cache_headers(request: Request, next: Next) -> Response {
    let is_immutable = request.uri().path().starts_with("/_app/immutable/");
    let mut response = next.run(request).await;
    if is_immutable && response.status().is_success() {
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

#[cfg(test)]
mod tests {
    use axum::{
        body::{to_bytes, Body},
        http::{Request, StatusCode},
    };
    use tower::ServiceExt;

    use super::*;

    #[tokio::test]
    async fn module_paths_handle_underscores_encoding_and_queries() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("_app/immutable/chunks")).unwrap();
        std::fs::write(dir.path().join("index.html"), "<html>shell</html>").unwrap();
        std::fs::write(
            dir.path().join("_app/immutable/chunks/_8tS2-kM.js"),
            "export{}",
        )
        .unwrap();
        let app = frontend(dir.path());
        for path in [
            "/_app/immutable/chunks/_8tS2-kM.js",
            "/_app/immutable/chunks/%5F8tS2-kM.js",
            "/_app/immutable/chunks/_8tS2-kM.js?v=1",
        ] {
            let response = app
                .clone()
                .oneshot(Request::get(path).body(Body::empty()).unwrap())
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::OK, "{path}");
            assert!(response
                .headers()
                .get(header::CONTENT_TYPE)
                .unwrap()
                .to_str()
                .unwrap()
                .contains("javascript"));
            assert_eq!(
                to_bytes(response.into_body(), 1024).await.unwrap(),
                "export{}"
            );
        }
    }

    #[tokio::test]
    async fn stale_modules_never_receive_the_spa_shell_or_immutable_cache() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("_app/immutable/chunks")).unwrap();
        std::fs::write(dir.path().join("index.html"), "<html>current shell</html>").unwrap();
        std::fs::write(
            dir.path().join("_app/immutable/chunks/current.js"),
            "export{}",
        )
        .unwrap();
        let app = frontend(dir.path());
        for path in ["/_app/immutable/chunks/PPVm8Dsz.js", "/_app/missing.js"] {
            let response = app
                .clone()
                .oneshot(Request::get(path).body(Body::empty()).unwrap())
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::NOT_FOUND, "{path}");
            assert_eq!(
                response.headers().get(header::CACHE_CONTROL),
                Some(&NO_CACHE)
            );
            assert_ne!(
                response.headers().get(header::CONTENT_TYPE),
                Some(&HeaderValue::from_static("text/html"))
            );
            let body = to_bytes(response.into_body(), 1024).await.unwrap();
            assert!(!String::from_utf8_lossy(&body).contains("current shell"));
        }
        let response = app
            .clone()
            .oneshot(
                Request::get("/_app/immutable/chunks/current.js")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            response.headers().get(header::CACHE_CONTROL),
            Some(&IMMUTABLE_CACHE)
        );
        assert!(response
            .headers()
            .get(header::CONTENT_TYPE)
            .unwrap()
            .to_str()
            .unwrap()
            .contains("javascript"));
        let response = app
            .oneshot(Request::get("/settings").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            response.headers().get(header::CACHE_CONTROL),
            Some(&NO_CACHE)
        );
        assert!(response
            .headers()
            .get(header::CONTENT_TYPE)
            .unwrap()
            .to_str()
            .unwrap()
            .starts_with("text/html"));
        assert_eq!(
            to_bytes(response.into_body(), 1024).await.unwrap(),
            "<html>current shell</html>"
        );
    }
}
