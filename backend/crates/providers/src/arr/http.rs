//! The one HTTP client shared by Sonarr and Radarr.
//!
//! Both speak the same `/api/v3/` API, differing only in the endpoint names
//! (`series` vs `movie`) and the id used for lookup. This module owns the
//! client, the auth header, base-path joining and status-to-error mapping.
//!
//! Base-path rule: a base of `https://host/sonarr` must reach
//! `https://host/sonarr/api/v3/...`. `Url::join` would replace the last path
//! segment, so joining is done by appending to the base string instead.

use std::time::Duration;

use flasharr_core::{domain::CoreError, ports::Secret};
use reqwest::{Client, Response, StatusCode, Url};
use serde::de::DeserializeOwned;

use crate::common::http::{build_client, HttpProfile, RedirectRule};

/// Every Sonarr and Radarr API path starts here.
pub const API_PATH: &str = "api/v3";

/// How long one API call may take.
pub const TIMEOUT: Duration = Duration::from_secs(20);
/// How long connecting may take.
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

const USER_AGENT: &str = "Flasharr/2.0";

/// Prefix of every error message from this provider.
pub const PROVIDER: &str = "Sonarr/Radarr";

/// How a Sonarr/Radarr failure becomes a [`CoreError`].
///
/// The message never contains the API key, full URL, or server response body.
pub mod errors {
    use super::*;

    /// Bad or missing API key (401, 403).
    pub fn auth() -> CoreError {
        CoreError::auth(format!("{PROVIDER}: the API key was rejected"))
    }

    /// Rate-limited (429).
    pub fn rate_limited(retry_after: Option<Duration>) -> CoreError {
        let delay = retry_after.unwrap_or(Duration::from_secs(60));
        CoreError::rate_limited(delay, format!("{PROVIDER}: asked to slow down"))
    }

    /// A 404: the title or command is not there.
    pub fn not_found(what: &str) -> CoreError {
        CoreError::not_found(format!("{PROVIDER}: {what} was not found"))
    }

    /// A body that did not parse or was structurally wrong.
    pub fn bad_body(what: &str) -> CoreError {
        CoreError::unavailable(format!("{PROVIDER}: unexpected response for {what}"))
    }

    /// Any other non-success HTTP status.
    pub fn http_status(status: StatusCode, what: &str) -> CoreError {
        CoreError::unavailable(format!(
            "{PROVIDER}: {what} answered HTTP {}",
            status.as_u16()
        ))
    }

    /// A transport failure (timeout, connection refused). Never includes the URL.
    pub fn transport(action: &str, error: &reqwest::Error) -> CoreError {
        crate::common::http::transport_error(PROVIDER, action, error)
    }
}

/// One Sonarr or Radarr server.
#[derive(Clone)]
pub struct ArrClient {
    inner: std::sync::Arc<Inner>,
}

struct Inner {
    client: Client,
    /// The normalized base, never with a trailing slash, never logged.
    base: String,
    api_key: Secret,
}

impl ArrClient {
    /// Builds the client against a base URL such as `https://host/sonarr`.
    ///
    /// Normalizes a trailing slash once, so path building is a plain append.
    pub fn new(base_url: &str, api_key: Secret) -> Result<Self, CoreError> {
        let base = base_url.trim().trim_end_matches('/');
        if base.is_empty() {
            return Err(CoreError::invalid(
                "Sonarr/Radarr: the base URL must not be empty",
            ));
        }
        // Reject a base that is not an absolute http(s) URL, so a typo does not
        // become a relative request.
        let parsed = Url::parse(base)
            .map_err(|_| CoreError::invalid("Sonarr/Radarr: the base URL is not a valid URL"))?;
        if parsed.scheme() != "http" && parsed.scheme() != "https" {
            return Err(CoreError::invalid(
                "Sonarr/Radarr: the base URL must start with http:// or https://",
            ));
        }
        if !parsed.username().is_empty()
            || parsed.password().is_some()
            || parsed.query().is_some()
            || parsed.fragment().is_some()
        {
            return Err(CoreError::invalid(
                "Sonarr/Radarr: the base URL must not contain credentials, a query, or a fragment",
            ));
        }
        let profile = HttpProfile {
            name: "sonarr-radarr",
            timeout: TIMEOUT,
            connect_timeout: CONNECT_TIMEOUT,
            user_agent: USER_AGENT,
            redirects: RedirectRule::SameOriginOnly,
        };
        Ok(Self {
            inner: std::sync::Arc::new(Inner {
                client: build_client(&profile)?,
                base: base.to_owned(),
                api_key,
            }),
        })
    }

    /// The base URL, for tests that assert on path joining. Never returned to
    /// the UI and never put in an error message.
    pub fn base(&self) -> &str {
        &self.inner.base
    }

    /// The full URL for an API path such as `series/42`.
    ///
    /// This is a plain string append, not `Url::join`, so `base` keeps its
    /// path (`/sonarr`).
    fn url(&self, path: &str) -> String {
        format!(
            "{}/{API_PATH}/{}",
            self.inner.base,
            path.trim_start_matches('/')
        )
    }

    /// GETs an API path and parses the JSON body into `T`.
    pub async fn get_json<T: DeserializeOwned>(
        &self,
        path: &str,
        what: &str,
    ) -> Result<T, CoreError> {
        let response = self
            .inner
            .client
            .get(self.url(path))
            .header("X-Api-Key", self.inner.api_key.expose())
            .send()
            .await
            .map_err(|error| errors::transport(what, &error))?;
        let response = classify(response, what).await?;
        response
            .json::<T>()
            .await
            .map_err(|_| errors::bad_body(what))
    }

    /// POSTs a JSON body to an API path and parses the JSON answer into `T`.
    pub async fn post_json<B: serde::Serialize, T: DeserializeOwned>(
        &self,
        path: &str,
        body: &B,
        what: &str,
    ) -> Result<T, CoreError> {
        let response = self
            .inner
            .client
            .post(self.url(path))
            .header("X-Api-Key", self.inner.api_key.expose())
            .json(body)
            .send()
            .await
            .map_err(|error| errors::transport(what, &error))?;
        let response = classify(response, what).await?;
        response
            .json::<T>()
            .await
            .map_err(|_| errors::bad_body(what))
    }

    /// PUTs a JSON body to an API path and parses the JSON answer into `T`.
    pub async fn put_json<B: serde::Serialize, T: DeserializeOwned>(
        &self,
        path: &str,
        body: &B,
        what: &str,
    ) -> Result<T, CoreError> {
        let response = self
            .inner
            .client
            .put(self.url(path))
            .header("X-Api-Key", self.inner.api_key.expose())
            .json(body)
            .send()
            .await
            .map_err(|error| errors::transport(what, &error))?;
        let response = classify(response, what).await?;
        response
            .json::<T>()
            .await
            .map_err(|_| errors::bad_body(what))
    }

    /// DELETEs an API path. Returns `Ok(())` on success.
    pub async fn delete(&self, path: &str, what: &str) -> Result<(), CoreError> {
        let response = self
            .inner
            .client
            .delete(self.url(path))
            .header("X-Api-Key", self.inner.api_key.expose())
            .send()
            .await
            .map_err(|error| errors::transport(what, &error))?;
        classify(response, what).await?;
        Ok(())
    }

    /// Sends a JSON body on a method whose response body is empty. Several v3
    /// write endpoints (`PUT episode/monitor`, `POST seasonpass`,
    /// `PUT series/editor`, bulk deletes) answer 200/204 with no body, so
    /// `put_json`/`post_json` would fail parsing. `write_method` is `PUT` or
    /// `DELETE`; POST is [`ArrClient::post_empty_body`].
    pub async fn put_empty<B: serde::Serialize>(
        &self,
        path: &str,
        body: &B,
        what: &str,
    ) -> Result<(), CoreError> {
        let response = self
            .inner
            .client
            .put(self.url(path))
            .header("X-Api-Key", self.inner.api_key.expose())
            .json(body)
            .send()
            .await
            .map_err(|error| errors::transport(what, &error))?;
        classify(response, what).await?;
        Ok(())
    }

    /// POSTs a JSON body to an API path whose response body is empty.
    pub async fn post_empty_body<B: serde::Serialize>(
        &self,
        path: &str,
        body: &B,
        what: &str,
    ) -> Result<(), CoreError> {
        let response = self
            .inner
            .client
            .post(self.url(path))
            .header("X-Api-Key", self.inner.api_key.expose())
            .json(body)
            .send()
            .await
            .map_err(|error| errors::transport(what, &error))?;
        classify(response, what).await?;
        Ok(())
    }

    /// POSTs with no body to an API path whose response body is empty.
    pub async fn post_empty(&self, path: &str, what: &str) -> Result<(), CoreError> {
        let response = self
            .inner
            .client
            .post(self.url(path))
            .header("X-Api-Key", self.inner.api_key.expose())
            .send()
            .await
            .map_err(|error| errors::transport(what, &error))?;
        classify(response, what).await?;
        Ok(())
    }

    /// DELETEs an API path with a JSON body; some bulk deletes take their ids
    /// in the body rather than the URL.
    pub async fn delete_with_body<B: serde::Serialize>(
        &self,
        path: &str,
        body: &B,
        what: &str,
    ) -> Result<(), CoreError> {
        let response = self
            .inner
            .client
            .delete(self.url(path))
            .header("X-Api-Key", self.inner.api_key.expose())
            .json(body)
            .send()
            .await
            .map_err(|error| errors::transport(what, &error))?;
        classify(response, what).await?;
        Ok(())
    }
}

/// Turns a non-success status into a typed [`CoreError`]; returns the response
/// untouched on 2xx.
async fn classify(response: Response, what: &str) -> Result<Response, CoreError> {
    if response.status().is_success() {
        return Ok(response);
    }
    let status = response.status();
    match status {
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => Err(errors::auth()),
        StatusCode::NOT_FOUND => Err(errors::not_found(what)),
        StatusCode::TOO_MANY_REQUESTS => {
            let retry_after = response
                .headers()
                .get(reqwest::header::RETRY_AFTER)
                .and_then(|value| value.to_str().ok())
                .and_then(|s| s.parse::<u64>().ok())
                .map(Duration::from_secs);
            Err(errors::rate_limited(retry_after))
        }
        _ => Err(errors::http_status(status, what)),
    }
}
