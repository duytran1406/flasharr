//! How TorBox failures become [`CoreError`] classes.
//!
//! The message never contains the API key or any part of a URL that carries
//! one (B-SEC-05, T20 FIX).

use std::time::Duration;

use flasharr_core::domain::CoreError;
use reqwest::{Response, StatusCode};

/// Prefix of every TorBox error message.
pub const PROVIDER: &str = "TorBox";

/// A wait for 429 without `Retry-After`.
const DEFAULT_RETRY_AFTER: Duration = Duration::from_secs(60);

/// Bad or missing API key (401, 403).
pub fn auth() -> CoreError {
    CoreError::auth(format!("{PROVIDER}: the API key was rejected"))
}

/// Rate-limited (429).
pub fn rate_limited(retry_after: Option<Duration>) -> CoreError {
    let delay = retry_after.unwrap_or(DEFAULT_RETRY_AFTER);
    CoreError::rate_limited(delay, format!("{PROVIDER}: asked to slow down"))
}

/// A body that did not parse or was structurally wrong.
pub fn bad_body(what: &str) -> CoreError {
    CoreError::unavailable(format!("{PROVIDER}: unexpected response for {what}"))
}

/// Any non-success HTTP status not covered by the other helpers.
pub fn http_status(status: StatusCode) -> CoreError {
    CoreError::unavailable(format!("{PROVIDER}: answered HTTP {}", status.as_u16()))
}

/// The torrent is not cached, the account has no access to it, or TorBox is down.
/// Maps to `Unavailable` so the planner moves to the next step.
pub fn not_available(detail: &str) -> CoreError {
    CoreError::unavailable(format!("{PROVIDER}: {detail}"))
}

/// A transport failure (timeout, connection refused). Never includes the URL.
pub fn transport(action: &str, error: &reqwest::Error) -> CoreError {
    crate::common::http::transport_error(PROVIDER, action, error)
}

/// Reads the status of a response and converts it to a [`CoreError`] when
/// unsuccessful. Returns `None` on 2xx.
pub async fn classify_response(response: Response, action: &str) -> Result<Response, CoreError> {
    match response.status() {
        s if s.is_success() => Ok(response),
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => Err(auth()),
        StatusCode::TOO_MANY_REQUESTS => {
            let retry_after = response
                .headers()
                .get(reqwest::header::RETRY_AFTER)
                .and_then(|value| value.to_str().ok())
                .and_then(|s| s.parse::<u64>().ok())
                .map(Duration::from_secs);
            Err(rate_limited(retry_after))
        }
        s => {
            // Read the body to surface the API error message, but do NOT put any
            // part of the url in the error (the key is in requestdl's url, T20).
            let detail = response
                .text()
                .await
                .unwrap_or_default()
                .chars()
                .take(200)
                .collect::<String>();
            if detail.is_empty() {
                Err(http_status(s))
            } else {
                Err(CoreError::unavailable(format!(
                    "{PROVIDER}: {action} answered HTTP {} — {detail}",
                    s.as_u16()
                )))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flasharr_core::domain::ErrorClass;

    #[test]
    fn auth_error_class() {
        assert_eq!(auth().class(), &ErrorClass::Auth);
    }

    #[test]
    fn rate_limited_uses_provided_delay() {
        let err = rate_limited(Some(Duration::from_secs(30)));
        assert_eq!(
            err.class(),
            &ErrorClass::RateLimited {
                retry_after: Duration::from_secs(30)
            }
        );
    }

    #[test]
    fn rate_limited_defaults_when_no_header() {
        let err = rate_limited(None);
        assert!(matches!(err.class(), ErrorClass::RateLimited { .. }));
    }

    #[test]
    fn not_available_is_unavailable() {
        assert_eq!(not_available("test").class(), &ErrorClass::Unavailable);
    }
}
