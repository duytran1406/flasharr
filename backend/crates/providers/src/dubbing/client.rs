//! Authenticated HTTP client for Dubarr V2 (`/api/v1/*`).
//!
//! Uses [`crate::common::http::build_client`] with [`RedirectRule::Never`] so
//! `Authorization: Bearer` headers can never leak across redirects.

use std::time::Duration;

use async_trait::async_trait;
use flasharr_core::{
    app::dubbing::{DubbingBinaryResponse, DubbingClient, DubbingJsonResponse, DubbingMethod},
    domain::CoreError,
    ports::Secret,
};
use reqwest::{header, Client, Method};
use serde_json::{json, Value};

use crate::common::http::{build_client, transport_error, HttpProfile, RedirectRule};

const DEFAULT_TIMEOUT: Duration = Duration::from_secs(60);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
const USER_AGENT: &str = "flasharr-v3-dubbing-bff";

/// Reqwest-based [`DubbingClient`] implementation.
#[derive(Debug, Clone)]
pub struct HttpDubbingClient {
    client: Client,
}

impl HttpDubbingClient {
    pub fn new() -> Result<Self, CoreError> {
        let profile = HttpProfile {
            name: "dubarr",
            timeout: DEFAULT_TIMEOUT,
            connect_timeout: CONNECT_TIMEOUT,
            user_agent: USER_AGENT,
            redirects: RedirectRule::Never,
        };
        Ok(Self {
            client: build_client(&profile)?,
        })
    }

    fn build_url(base_url: &str, path_and_query: &str) -> Result<String, CoreError> {
        let base = base_url.trim().trim_end_matches('/');
        if !(base.starts_with("http://") || base.starts_with("https://")) {
            return Err(CoreError::invalid(
                "Dubarr base URL must start with http:// or https://.",
            ));
        }
        if !path_and_query.starts_with("/api/v1/") {
            return Err(CoreError::invalid("Invalid upstream Dubarr path."));
        }
        Ok(format!("{base}{path_and_query}"))
    }

    fn to_reqwest_method(method: DubbingMethod) -> Method {
        match method {
            DubbingMethod::Get => Method::GET,
            DubbingMethod::Post => Method::POST,
            DubbingMethod::Put => Method::PUT,
            DubbingMethod::Patch => Method::PATCH,
            DubbingMethod::Delete => Method::DELETE,
        }
    }
}

#[async_trait]
impl DubbingClient for HttpDubbingClient {
    async fn health(
        &self,
        base_url: &str,
        api_key: Option<&Secret>,
        timeout_ms: u64,
    ) -> Result<DubbingJsonResponse, CoreError> {
        let url = Self::build_url(base_url, "/api/v1/health")?;
        let mut req = self
            .client
            .get(url)
            .timeout(Duration::from_millis(timeout_ms.max(250)));
        if let Some(key) = api_key {
            req = req.bearer_auth(key.expose());
        }
        let resp = req
            .send()
            .await
            .map_err(|err| transport_error("dubarr", "health check", &err))?;
        parse_json_response(resp).await
    }

    async fn request_json(
        &self,
        base_url: &str,
        api_key: &Secret,
        method: DubbingMethod,
        path_and_query: &str,
        body: Option<Value>,
    ) -> Result<DubbingJsonResponse, CoreError> {
        let url = Self::build_url(base_url, path_and_query)?;
        let mut req = self
            .client
            .request(Self::to_reqwest_method(method), url)
            .bearer_auth(api_key.expose())
            .header(header::ACCEPT, "application/json");
        if let Some(payload) = body {
            req = req.json(&payload);
        }
        let resp = req
            .send()
            .await
            .map_err(|err| transport_error("dubarr", "request", &err))?;
        parse_json_response(resp).await
    }

    async fn request_bytes(
        &self,
        base_url: &str,
        api_key: &Secret,
        path_and_query: &str,
    ) -> Result<DubbingBinaryResponse, CoreError> {
        let url = Self::build_url(base_url, path_and_query)?;
        let resp = self
            .client
            .get(url)
            .bearer_auth(api_key.expose())
            .send()
            .await
            .map_err(|err| transport_error("dubarr", "stream request", &err))?;
        let status = resp.status().as_u16();
        let content_type = resp
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("application/octet-stream")
            .to_owned();
        let bytes = resp
            .bytes()
            .await
            .map_err(|err| transport_error("dubarr", "stream body", &err))?
            .to_vec();
        Ok(DubbingBinaryResponse {
            status,
            content_type,
            bytes,
        })
    }

    async fn request_raw_json(
        &self,
        base_url: &str,
        api_key: &Secret,
        path_and_query: &str,
    ) -> Result<DubbingBinaryResponse, CoreError> {
        let url = Self::build_url(base_url, path_and_query)?;
        let resp = self
            .client
            .get(url)
            .bearer_auth(api_key.expose())
            .header(header::ACCEPT, "application/json")
            .send()
            .await
            .map_err(|err| transport_error("dubarr", "raw json request", &err))?;
        let status = resp.status().as_u16();
        let content_type = resp
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .filter(|ct| !ct.trim().is_empty())
            .unwrap_or("application/json")
            .to_owned();
        let bytes = resp
            .bytes()
            .await
            .map_err(|err| transport_error("dubarr", "raw json body", &err))?
            .to_vec();
        Ok(DubbingBinaryResponse {
            status,
            content_type,
            bytes,
        })
    }
}

async fn parse_json_response(resp: reqwest::Response) -> Result<DubbingJsonResponse, CoreError> {
    let status = resp.status().as_u16();
    let text = resp
        .text()
        .await
        .map_err(|err| transport_error("dubarr", "response body", &err))?;
    let trimmed = text.trim();
    let body = if trimmed.is_empty() {
        Value::Null
    } else {
        serde_json::from_str::<Value>(trimmed).unwrap_or_else(|_| json!({ "raw": trimmed }))
    };
    Ok(DubbingJsonResponse { status, body })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_url_rejects_invalid_base_and_paths() {
        assert_eq!(
            HttpDubbingClient::build_url("http://192.168.1.200:8787/", "/api/v1/health").unwrap(),
            "http://192.168.1.200:8787/api/v1/health"
        );
        assert!(HttpDubbingClient::build_url("ftp://host", "/api/v1/health").is_err());
        assert!(HttpDubbingClient::build_url("http://host", "/etc/passwd").is_err());
    }
}
