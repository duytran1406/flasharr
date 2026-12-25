//! `GET /api/capabilities`: which features this build offers. Public, so the
//! login page can tell what to show before anyone is logged in.

use axum::{extract::State, Json};
use serde::Serialize;
use ts_rs::TS;

use crate::http::state::AppState;

/// Body of `GET /api/capabilities`.
#[derive(Debug, Serialize, TS)]
#[ts(export)]
pub struct CapabilitiesResponse {
    /// Feature names, for example `search`. Pages for missing features show
    /// "not in this build" instead of calling endpoints that do not exist.
    pub features: Vec<String>,
}

/// Lists the features wired into this build.
pub async fn capabilities(State(state): State<AppState>) -> Json<CapabilitiesResponse> {
    let mut features = state.capabilities.as_ref().clone();
    if let Some(dubbing) = &state.dubbing {
        if !features.iter().any(|f| f == "dubbing") && dubbing.is_capability_active().await {
            features.push("dubbing".to_owned());
        }
    }
    Json(CapabilitiesResponse { features })
}

#[cfg(test)]
mod tests {
    use axum::http::{Method, StatusCode};

    use crate::http::routes::testing::call;

    #[tokio::test]
    async fn capabilities_are_public_and_empty_until_features_are_wired() {
        let (status, json) = call(Method::GET, "/api/capabilities").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(json["features"], serde_json::json!([]));
    }
}
