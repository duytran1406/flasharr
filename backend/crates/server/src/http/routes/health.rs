//! `GET /api/health`: liveness and the build stamp. Public.

use axum::Json;
use serde::Serialize;
use ts_rs::TS;

use crate::build_info;

/// Body of `GET /api/health`.
#[derive(Debug, Serialize, TS)]
#[ts(export)]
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
        commit: build_info::COMMIT.as_str(),
        built_at: build_info::BUILT_AT.as_str(),
    })
}

#[cfg(test)]
mod tests {
    use axum::http::{Method, StatusCode};

    use crate::{build_info, http::routes::testing::call};

    #[tokio::test]
    async fn health_reports_status_and_build_stamp_without_a_session() {
        let (status, json) = call(Method::GET, "/api/health").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(json["status"], "ok");
        assert_eq!(json["version"], build_info::VERSION);
        assert_eq!(json["commit"], build_info::COMMIT.as_str());
        assert_eq!(json["built_at"], build_info::BUILT_AT.as_str());
        assert_eq!(json.as_object().map(|object| object.len()), Some(4));
    }
}
