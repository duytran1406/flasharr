//! Wire types of the API, exported to TypeScript (`adr/0004`).
//!
//! Every request and response type the frontend uses derives `ts_rs::TS` with
//! `#[ts(export)]`. Running the server's tests writes them to
//! `frontend/src/lib/api/generated/` (see `backend/.cargo/config.toml`).
//! Fields of type `u64` or `i64` carry `#[ts(type = "number")]`.

pub mod acquisitions;
pub mod auth;
pub mod catalog;
pub mod discovery;
pub mod dubbing;
pub mod events;
pub mod library;
pub mod library_admin;
pub mod library_config;
pub mod library_migrate;
pub mod library_write;
pub mod p0_features;
pub mod plugins;
pub mod searches;
pub mod settings;
pub mod sources;
pub mod subtitles;
pub mod system_doctor;
pub mod system_logs;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

pub use events::{AcquisitionStateDto, EventDto, ProgressDto};

use super::error::ErrorCode;

/// The body of every error response.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ErrorResponse {
    pub error: ErrorPayload,
}

/// What went wrong.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ErrorPayload {
    pub code: ErrorCode,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub details: Option<Value>,
}

#[cfg(test)]
mod tests {
    use axum::{body::to_bytes, response::IntoResponse};
    use flasharr_core::domain::{CoreError, FieldError};

    use super::*;
    use crate::http::error::ApiError;

    async fn body_of(error: ApiError) -> ErrorResponse {
        let response = error.into_response();
        let bytes = to_bytes(response.into_body(), 64 * 1024).await.unwrap();
        serde_json::from_slice(&bytes).unwrap()
    }

    #[tokio::test]
    async fn the_exported_type_matches_what_the_server_sends() {
        let plain = body_of(ApiError::session_required()).await;
        assert_eq!(plain.error.code, ErrorCode::SessionRequired);
        assert!(plain.error.details.is_none());

        let field = FieldError {
            field: "port".into(),
            message: "too big".into(),
        };
        let invalid = body_of(CoreError::invalid_fields("bad", vec![field]).into()).await;
        assert_eq!(invalid.error.code, ErrorCode::Invalid);
        assert_eq!(invalid.error.details.unwrap()["fields"][0]["field"], "port");
    }
}

pub mod youtube;
