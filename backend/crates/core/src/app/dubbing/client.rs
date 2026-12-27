//! Port trait for communicating with the Dubarr V2 HTTP API.

use async_trait::async_trait;
use serde_json::Value;

use super::models::{DubbingBinaryResponse, DubbingJsonResponse, DubbingMethod};
use crate::{domain::CoreError, ports::Secret};

/// Upstream client implemented by `flasharr-providers::dubbing::HttpDubbingClient`.
#[async_trait]
pub trait DubbingClient: Send + Sync {
    /// Checks `GET {base_url}/api/v1/health` with a short timeout.
    async fn health(
        &self,
        base_url: &str,
        api_key: Option<&Secret>,
        timeout_ms: u64,
    ) -> Result<DubbingJsonResponse, CoreError>;

    /// Sends an authenticated JSON request to `{base_url}{path_and_query}`.
    ///
    /// Implementations must send `Authorization: Bearer <api_key>` in a header,
    /// never in the query string, and must never log the secret.
    async fn request_json(
        &self,
        base_url: &str,
        api_key: &Secret,
        method: DubbingMethod,
        path_and_query: &str,
        body: Option<Value>,
    ) -> Result<DubbingJsonResponse, CoreError>;

    /// Fetches binary/text stream bytes (e.g. speaker MP3 clip, VTT/SRT export).
    async fn request_bytes(
        &self,
        base_url: &str,
        api_key: &Secret,
        path_and_query: &str,
    ) -> Result<DubbingBinaryResponse, CoreError>;

    /// Fetches raw JSON response bytes without parsing into a `serde_json::Value` DOM.
    async fn request_raw_json(
        &self,
        base_url: &str,
        api_key: &Secret,
        path_and_query: &str,
    ) -> Result<DubbingBinaryResponse, CoreError> {
        let res = self
            .request_json(base_url, api_key, DubbingMethod::Get, path_and_query, None)
            .await?;
        let bytes = serde_json::to_vec(&res.body)
            .map_err(|_| CoreError::permanent("cannot serialize dubarr JSON response"))?;
        Ok(DubbingBinaryResponse {
            status: res.status,
            content_type: "application/json".to_owned(),
            bytes,
        })
    }
}
