//! One place to set the timeouts, the user agent, transport mode, egress route,
//! DNS rebind guard, and redirect rule of a client.
//!
//! Every provider builds its clients through [`build_client`] or
//! [`build_client_with_options`], so these rules hold everywhere:
//!
//! - Every request has a total timeout and a connect timeout.
//! - Redirects are never followed to another origin (scheme, host and port), so
//!   cookies, API keys and auth headers set on a request cannot reach a third
//!   party (`ACCEPTANCE.md` B-SEC-11).
//! - No cookie store: providers that need cookies keep them explicitly per
//!   instance, so one account's session can never leak into another's requests.

use std::{sync::Arc, time::Duration};

use flasharr_core::domain::CoreError;
use reqwest::{redirect, Client, Proxy, Url};
use sha2::{Digest, Sha256};

use super::net_guard::{AntiRebindResolver, DnsGuardPolicy};

/// Environment variable naming an optional outbound VPN proxy URL (e.g. `http://gluetun:8888`).
pub const VPN_PROXY_ENV: &str = "FLASHARR_VPN_PROXY_URL";

/// Idle connections kept per host on pooled HTTP clients.
pub const POOL_IDLE_PER_HOST: usize = 16;
/// Idle connection TTL on pooled HTTP clients.
pub const POOL_IDLE_TIMEOUT: Duration = Duration::from_secs(90);

/// How a client treats a redirect response.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RedirectRule {
    /// Return the 3xx response to the caller.
    Never,
    /// Follow up to [`MAX_SAME_ORIGIN_REDIRECTS`] hops within the origin of the
    /// request; stop and return the 3xx at the first hop to another origin.
    SameOriginOnly,
}

/// Transport multiplexing strategy for a client.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TransportMode {
    /// Persistent HTTP/2 keep-alive with adaptive windows (API, metadata, manifests).
    #[default]
    ApiH2,
    /// Dedicated HTTP/1.1 connections so parallel Range workers avoid shared H2 contention.
    RangeHttp1,
}

/// Outbound network egress route for split-tunnel deployments (ADR-0021).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum EgressRoute {
    /// Direct egress (default; matches Media Server residential WAN IP).
    #[default]
    Direct,
    /// Route through an explicit HTTP/SOCKS5 proxy URL (e.g. `http://gluetun:8888`).
    VpnProxy { url: String },
    /// Route through `FLASHARR_VPN_PROXY_URL` when set, otherwise `Direct`.
    EnvVpnProxy,
}

/// Optional transport, DNS-guard, and egress overrides for [`build_client_with_options`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ClientBuildOptions {
    pub transport: TransportMode,
    pub egress: EgressRoute,
    pub dns_guard: Option<DnsGuardPolicy>,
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

/// Reads the optional VPN proxy URL from [`VPN_PROXY_ENV`].
pub fn vpn_proxy_url_from_env() -> Option<String> {
    std::env::var(VPN_PROXY_ENV)
        .ok()
        .map(|val| val.trim().to_owned())
        .filter(|val| !val.is_empty())
}

/// Returns a deterministic, non-sensitive egress identifier for S2S responses (ADR-0021).
pub fn egress_tag(route: &EgressRoute) -> String {
    let resolved = match route {
        EgressRoute::Direct => return "direct".to_owned(),
        EgressRoute::VpnProxy { url } => Some(url.trim().to_owned()),
        EgressRoute::EnvVpnProxy => vpn_proxy_url_from_env(),
    };
    let Some(proxy_url) = resolved.filter(|u| !u.is_empty()) else {
        return "direct".to_owned();
    };
    let digest = Sha256::digest(proxy_url.as_bytes());
    let mut hex = String::with_capacity(8);
    for byte in digest.iter().take(4) {
        hex.push_str(&format!("{byte:02x}"));
    }
    format!("proxy:{hex}")
}

/// Builds a client for a profile using default `ApiH2` transport and `Direct` egress.
pub fn build_client(profile: &HttpProfile) -> Result<Client, CoreError> {
    build_client_with_options(profile, &ClientBuildOptions::default())
}

/// Builds a client applying explicit transport mode, split-tunnel egress, and DNS guard.
pub fn build_client_with_options(
    profile: &HttpProfile,
    opts: &ClientBuildOptions,
) -> Result<Client, CoreError> {
    let policy = match profile.redirects {
        RedirectRule::Never => redirect::Policy::none(),
        RedirectRule::SameOriginOnly => redirect::Policy::custom(same_origin_policy),
    };
    let mut builder = Client::builder()
        .timeout(profile.timeout)
        .connect_timeout(profile.connect_timeout)
        .user_agent(profile.user_agent)
        .tcp_nodelay(true)
        .pool_max_idle_per_host(POOL_IDLE_PER_HOST)
        .pool_idle_timeout(POOL_IDLE_TIMEOUT)
        .redirect(policy);

    builder = match opts.transport {
        TransportMode::ApiH2 => builder.http2_adaptive_window(true),
        TransportMode::RangeHttp1 => builder.http1_only(),
    };

    if let Some(ref guard) = opts.dns_guard {
        builder = builder.dns_resolver(Arc::new(AntiRebindResolver::new(guard.clone())));
    }

    if let Some(proxy_url) = resolve_proxy_url(&opts.egress) {
        let proxy = Proxy::all(&proxy_url).map_err(|_| {
            CoreError::invalid(format!(
                "invalid proxy URL configured for {} egress",
                profile.name
            ))
        })?;
        builder = builder.proxy(proxy);
    }

    builder.build().map_err(|error| {
        tracing::error!(profile = profile.name, %error, "cannot build an HTTP client");
        CoreError::permanent(format!("cannot build the {} HTTP client", profile.name))
    })
}

fn resolve_proxy_url(route: &EgressRoute) -> Option<String> {
    match route {
        EgressRoute::Direct => None,
        EgressRoute::VpnProxy { url } => {
            let trimmed = url.trim();
            (!trimmed.is_empty()).then(|| trimmed.to_owned())
        }
        EgressRoute::EnvVpnProxy => vpn_proxy_url_from_env(),
    }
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

    fn test_profile() -> HttpProfile {
        HttpProfile {
            name: "test",
            timeout: Duration::from_secs(1),
            connect_timeout: Duration::from_secs(1),
            user_agent: "flasharr-test",
            redirects: RedirectRule::SameOriginOnly,
        }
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
    fn builds_api_h2_and_range_http1_clients_with_dns_guard() {
        let profile = test_profile();
        assert!(build_client(&profile).is_ok());

        let range_opts = ClientBuildOptions {
            transport: TransportMode::RangeHttp1,
            egress: EgressRoute::Direct,
            dns_guard: Some(DnsGuardPolicy::StrictPublic),
        };
        assert!(build_client_with_options(&profile, &range_opts).is_ok());

        let lan_opts = ClientBuildOptions {
            transport: TransportMode::ApiH2,
            egress: EgressRoute::Direct,
            dns_guard: Some(DnsGuardPolicy::allow_hosts(["192.168.1.200", "127.0.0.1"])),
        };
        assert!(build_client_with_options(&profile, &lan_opts).is_ok());
    }

    #[test]
    fn vpn_proxy_option_accepts_valid_and_rejects_malformed_url() {
        let profile = test_profile();
        let valid = ClientBuildOptions {
            transport: TransportMode::ApiH2,
            egress: EgressRoute::VpnProxy {
                url: "http://127.0.0.1:8888".to_owned(),
            },
            dns_guard: None,
        };
        assert!(build_client_with_options(&profile, &valid).is_ok());

        let bad = ClientBuildOptions {
            transport: TransportMode::ApiH2,
            egress: EgressRoute::VpnProxy {
                url: "://not a proxy url".to_owned(),
            },
            dns_guard: None,
        };
        assert!(build_client_with_options(&profile, &bad).is_err());
    }

    #[test]
    fn egress_tag_redacts_proxy_url() {
        assert_eq!(egress_tag(&EgressRoute::Direct), "direct");
        let tag = egress_tag(&EgressRoute::VpnProxy {
            url: "http://user:secret@gluetun:8888".to_owned(),
        });
        assert!(tag.starts_with("proxy:"));
        assert_eq!(tag.len(), "proxy:".len() + 8);
        assert!(!tag.contains("secret"));
    }
}
