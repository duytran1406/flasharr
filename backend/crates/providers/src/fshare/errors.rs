//! How Fshare failures become [`CoreError`] classes.
//!
//! `specs/fshare.md` section 4: the only codes the legacy code recognises are
//! `code == 200` for success (login, user, download) and `status == 404` in the
//! file-information body. Everything else is classified by HTTP status. Unlike
//! the legacy code, the cause of each failure is kept in the message, so "file
//! gone" and "session expired" do not end up as a generic scraping error
//! (bug B-FSH-05).

use std::time::Duration;

use flasharr_core::domain::{CoreError, ErrorClass};
use reqwest::{header::RETRY_AFTER, Response, StatusCode};

/// Wait used when Fshare answers 429 without a usable `Retry-After`.
pub const DEFAULT_RETRY_AFTER: Duration = Duration::from_secs(60);

/// Prefix of every Fshare error message.
pub const PROVIDER: &str = "Fshare";

/// Fshare refused the email and password.
pub fn login_refused(detail: Option<&str>) -> CoreError {
    let detail = detail.map(short).filter(|text| !text.is_empty());
    CoreError::auth(match detail {
        Some(text) => format!("{PROVIDER} refused the email or password ({text})"),
        None => format!("{PROVIDER} refused the email or password"),
    })
}

/// The file behind a link does not exist (any more).
pub fn file_gone() -> CoreError {
    CoreError::not_found(format!("{PROVIDER}: the file no longer exists"))
}

/// The response could not be read or lacked what was asked for.
pub fn unexpected(action: &str) -> CoreError {
    CoreError::unavailable(format!("{PROVIDER}: unexpected response to {action}"))
}

/// Classifies a non-success HTTP status of `action`.
pub fn from_status(action: &str, response: &Response) -> CoreError {
    let status = response.status();
    let message = format!("{PROVIDER}: {action} answered HTTP {}", status.as_u16());
    match status {
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => CoreError::auth(message),
        StatusCode::NOT_FOUND | StatusCode::GONE => CoreError::not_found(message),
        StatusCode::TOO_MANY_REQUESTS => CoreError::rate_limited(retry_after(response), message),
        status if status.is_server_error() => CoreError::transient(message),
        _ => CoreError::unavailable(message),
    }
}

fn retry_after(response: &Response) -> Duration {
    response
        .headers()
        .get(RETRY_AFTER)
        .and_then(|value| value.to_str().ok())
        .and_then(|text| text.trim().parse::<u64>().ok())
        .map_or(DEFAULT_RETRY_AFTER, Duration::from_secs)
}

/// One error from two attempts (the API, then the web site). The class is the
/// most specific of the two; the message keeps both causes.
pub fn combine(api: &CoreError, web: &CoreError) -> CoreError {
    let class = if rank(web.class()) >= rank(api.class()) {
        web.class()
    } else {
        api.class()
    };
    CoreError::new(
        class.clone(),
        format!("{}; web fallback: {}", api.message(), web.message()),
    )
}

fn rank(class: &ErrorClass) -> u8 {
    match class {
        ErrorClass::NotFound => 6,
        ErrorClass::Auth => 5,
        ErrorClass::RateLimited { .. } => 4,
        ErrorClass::Invalid | ErrorClass::Permanent => 3,
        ErrorClass::Transient => 2,
        ErrorClass::Unavailable => 1,
    }
}

/// A message from Fshare, cut to a short single line.
fn short(text: &str) -> String {
    let line = text.lines().next().unwrap_or("").trim();
    line.chars().take(120).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn combining_keeps_both_causes_and_the_specific_class() {
        let api = CoreError::auth("Fshare: download link answered HTTP 403");
        let web = file_gone();
        let both = combine(&api, &web);
        assert_eq!(both.class(), &ErrorClass::NotFound);
        assert!(both.message().contains("HTTP 403") && both.message().contains("no longer exists"));

        let transient = CoreError::transient("Fshare: download link timed out");
        let unexpected = unexpected("the download page");
        assert_eq!(
            combine(&transient, &unexpected).class(),
            &ErrorClass::Transient
        );
    }

    #[test]
    fn refusals_are_auth_with_a_short_detail() {
        let error = login_refused(Some("Sai email hoặc mật khẩu\nmore"));
        assert_eq!(error.class(), &ErrorClass::Auth);
        assert!(error.message().ends_with("(Sai email hoặc mật khẩu)"));
        assert_eq!(
            login_refused(None).message(),
            "Fshare refused the email or password"
        );
    }
}
