//! How Prowlarr failures become [`CoreError`] classes (`CoreError`'s message
//! never contains a secret, so a failing url is never named).

use std::time::Duration;

use flasharr_core::domain::CoreError;
use reqwest::Response;

/// Prefix of every Prowlarr error message.
pub const PROVIDER: &str = "Prowlarr";

/// A wait used for a 429 without a usable `Retry-After`.
const DEFAULT_RETRY_AFTER: Duration = Duration::from_secs(60);

/// The configured url is not a usable Prowlarr base.
pub fn bad_base() -> CoreError {
    CoreError::invalid(format!("{PROVIDER}: the base url is not valid"))
}

/// A response body could not be read as it should be.
pub fn bad_body(what: &str) -> CoreError {
    CoreError::unavailable(format!("{PROVIDER}: unexpected response for {what}"))
}

/// The API key was rejected.
pub fn auth() -> CoreError {
    CoreError::auth(format!("{PROVIDER}: the API key was rejected"))
}

/// Prowlarr asked to slow down.
pub fn rate_limited() -> CoreError {
    CoreError::rate_limited(
        DEFAULT_RETRY_AFTER,
        format!("{PROVIDER} asked to slow down"),
    )
}

/// A server-side failure, worth a retry.
pub fn transient() -> CoreError {
    CoreError::transient(format!("{PROVIDER}: the server had a problem"))
}

/// A non-success status outside the named classes.
pub fn status(status: reqwest::StatusCode) -> CoreError {
    CoreError::unavailable(format!("{PROVIDER}: answered HTTP {}", status.as_u16()))
}

/// Reads a response body to the end, capped at `limit` bytes and checked for
/// UTF-8 (P5). The message never names the url it came from.
pub async fn read_body(response: Response, limit: usize) -> Result<String, CoreError> {
    if response
        .content_length()
        .is_some_and(|size| size > limit as u64)
    {
        return Err(bad_body("the search: the body is too large"));
    }
    let mut body = Vec::new();
    let mut response = response;
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| bad_body("the search: the body could not be read"))?
    {
        if body.len().saturating_add(chunk.len()) > limit {
            return Err(bad_body("the search: the body is too large"));
        }
        body.extend_from_slice(&chunk);
    }
    String::from_utf8(body).map_err(|_| bad_body("the search: the body is not UTF-8"))
}
