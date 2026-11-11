//! `GET /api/health`: liveness and the build stamp.

use axum::Json;
use serde::Serialize;

use crate::build_info;

/// Body of `GET /api/health`.
#[derive(Debug, Serialize)]
pub struct HealthResponse {
    pub status: &'static str,
    pub version: &'static str,
    pub commit: &'static str,
    pub built_at: &'static str,
}

/// Reports that the process is up and which build it is.
pub async fn health() -> Json<HealthResponse> {
    Json(HealthResponse {
        status: "ok",
        version: build_info::VERSION,
        commit: build_info::COMMIT,
        built_at: build_info::BUILT_AT,
    })
}

#[cfg(test)]
mod tests {
    use axum::{
        body::{to_bytes, Body},
        http::{Request, StatusCode},
    };
    use serde_json::Value;
    use tower::ServiceExt;

    use crate::{build_info, http::router};

    async fn get(path: &str) -> (StatusCode, Vec<u8>) {
        let request = Request::builder().uri(path).body(Body::empty()).unwrap();
        let response = router().oneshot(request).await.unwrap();
        let status = response.status();
        let body = to_bytes(response.into_body(), 64 * 1024).await.unwrap();
        (status, body.to_vec())
    }

    #[tokio::test]
    async fn health_reports_status_and_build_stamp() {
        let (status, body) = get("/api/health").await;
        assert_eq!(status, StatusCode::OK);
        let json: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(json["status"], "ok");
        assert_eq!(json["version"], build_info::VERSION);
        assert_eq!(json["commit"], build_info::COMMIT);
        assert_eq!(json["built_at"], build_info::BUILT_AT);
        assert_eq!(json.as_object().unwrap().len(), 4);
    }

    #[tokio::test]
    async fn an_unknown_path_is_not_found() {
        let (status, _) = get("/api/nope").await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }
}
