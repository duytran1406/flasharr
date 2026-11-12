//! The one way providers build HTTP clients.
//!
//! A [`HttpProfile`] names the timeouts, the user agent and the redirect rule of a
//! client. Every provider builds its clients through [`build_client`], so these
//! rules hold everywhere:
//!
//! - Every request has a total timeout and a connect timeout.
//! - Redirects are never followed to another origin (scheme, host and port), so
//!   cookies, API keys and auth headers set on a request cannot reach a third
//!   party (`ACCEPTANCE.md` B-SEC-11). A provider that needs a cross-origin hop
//!   handles the 3xx itself and decides what to send.
//! - No cookie store: providers that need cookies keep them explicitly per
//!   instance, so one account's session can never leak into another's requests.

use std::time::Duration;

use flasharr_core::domain::CoreError;
use reqwest::{redirect, Client, Url};

/// How a client treats a redirect response.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RedirectRule {
    /// Return the 3xx response to the caller.
    Never,
    /// Follow up to [`MAX_SAME_ORIGIN_REDIRECTS`] hops within the origin of the
    /// request; stop and return the 3xx at the first hop to another origin.
    SameOriginOnly,
}

/// Hops a [`RedirectRule::SameOriginOnly`] client follows before giving up.
pub const MAX_SAME_ORIGIN_REDIRECTS: usize = 5;

/// Timeouts, user agent and redirect rule of one client.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpProfile {
    /// For logs only.
    pub name: &'static str,
    /// Upper bound for a whole request, body included.
    pub timeout: Duration,
    pub connect_timeout: Duration,
    pub user_agent: &'static str,
    pub redirects: RedirectRule,
}

/// Builds a client for a profile.
pub fn build_client(profile: &HttpProfile) -> Result<Client, CoreError> {
    let policy = match profile.redirects {
        RedirectRule::Never => redirect::Policy::none(),
        RedirectRule::SameOriginOnly => redirect::Policy::custom(same_origin_policy),
    };
    Client::builder()
        .timeout(profile.timeout)
        .connect_timeout(profile.connect_timeout)
        .user_agent(profile.user_agent)
        .redirect(policy)
        .build()
        .map_err(|error| {
            tracing::error!(profile = profile.name, %error, "cannot build an HTTP client");
            CoreError::permanent(format!("cannot build the {} HTTP client", profile.name))
        })
}

fn same_origin_policy(attempt: redirect::Attempt<'_>) -> redirect::Action {
    if attempt.previous().len() > MAX_SAME_ORIGIN_REDIRECTS {
        return attempt.error("too many redirects");
    }
    let leaves_origin = attempt
        .previous()
        .first()
        .is_some_and(|first| !same_origin(first, attempt.url()));
    if leaves_origin {
        attempt.stop()
    } else {
        attempt.follow()
    }
}

/// True when both URLs have the same scheme, host and port.
pub fn same_origin(a: &Url, b: &Url) -> bool {
    a.scheme() == b.scheme()
        && a.host_str() == b.host_str()
        && a.port_or_known_default() == b.port_or_known_default()
}

/// Classifies a transport failure: a timeout or a refused connection is
/// `Transient`; anything else is `Unavailable`. The message names the provider
/// and never contains the URL (it may carry a credential).
pub fn transport_error(provider: &str, action: &str, error: &reqwest::Error) -> CoreError {
    let kind = if error.is_timeout() {
        "timed out"
    } else if error.is_connect() {
        "could not connect"
    } else if error.is_decode() || error.is_body() {
        "sent an unreadable response"
    } else {
        "request failed"
    };
    let message = format!("{provider}: {action} {kind}");
    if error.is_timeout() || error.is_connect() {
        CoreError::transient(message)
    } else {
        CoreError::unavailable(message)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(text: &str) -> Url {
        Url::parse(text).unwrap()
    }

    #[test]
    fn origins_compare_scheme_host_and_port() {
        assert!(same_origin(
            &url("https://a.test/x"),
            &url("https://a.test:443/y?z")
        ));
        assert!(!same_origin(
            &url("https://a.test/x"),
            &url("http://a.test/x")
        ));
        assert!(!same_origin(
            &url("https://a.test/x"),
            &url("https://b.test/x")
        ));
        assert!(!same_origin(
            &url("http://127.0.0.1:1/"),
            &url("http://127.0.0.1:2/")
        ));
    }

    #[test]
    fn a_profile_builds_a_client() {
        let profile = HttpProfile {
            name: "test",
            timeout: Duration::from_secs(1),
            connect_timeout: Duration::from_secs(1),
            user_agent: "flasharr-test",
            redirects: RedirectRule::SameOriginOnly,
        };
        assert!(build_client(&profile).is_ok());
    }
}
