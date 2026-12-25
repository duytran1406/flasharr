//! M10 Trusted Reverse-Proxy / Authelia SSO header authentication and header API
//! key helpers (`ADR-0015`).
//!
//! Enforces the Strict Zero-Spoof Security Rule: reverse-proxy identity headers
//! (`Remote-User` by default, or `FLASHARR_PROXY_USER_HEADER`) are trusted ONLY
//! when `auth_mode` is `trusted_proxy` or `hybrid`, `trusted_proxies` is
//! non-empty, the direct TCP socket peer IP matches at least one configured
//! IPv4/IPv6 CIDR, and the header carries a single non-empty printable username.

use std::{
    env, fmt,
    net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr},
    str::FromStr,
};

use axum::{
    extract::ConnectInfo,
    http::{header, HeaderMap, HeaderName, Request},
};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use flasharr_core::ports::UserRole;

use super::auth_layer::SessionUser;

/// Environment variable selecting `builtin`, `trusted_proxy`, or `hybrid`.
pub const AUTH_MODE_VAR: &str = "FLASHARR_AUTH_MODE";
/// Environment variable naming the reverse-proxy username header.
pub const PROXY_USER_HEADER_VAR: &str = "FLASHARR_PROXY_USER_HEADER";
/// Environment variable listing trusted reverse-proxy IPv4/IPv6 CIDRs.
pub const TRUSTED_PROXIES_VAR: &str = "FLASHARR_TRUSTED_PROXIES";
/// Default reverse-proxy username header forwarded by Authelia / Authentik.
pub const DEFAULT_PROXY_USER_HEADER: &str = "Remote-User";
/// Single-administrator owner user id in Flasharr's `users` store.
pub const OWNER_USER_ID: i64 = 1;
/// Maximum accepted length of a proxy-forwarded username.
pub const MAX_PROXY_USERNAME_LEN: usize = 128;

/// HTTP API authentication mode (`FLASHARR_AUTH_MODE`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuthMode {
    /// Local `flasharr_session` cookie or header API key; proxy headers ignored.
    #[default]
    Builtin,
    /// CIDR-verified reverse-proxy user header only.
    TrustedProxy,
    /// Accepts `flasharr_session` cookie, header API key, or CIDR-verified proxy header.
    Hybrid,
}

impl AuthMode {
    /// Canonical lowercase configuration name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Builtin => "builtin",
            Self::TrustedProxy => "trusted_proxy",
            Self::Hybrid => "hybrid",
        }
    }

    /// Parses `builtin`, `trusted_proxy`, or `hybrid` (case-insensitive).
    pub fn parse_mode(raw: &str) -> Result<Self, ProxyConfigError> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "" | "builtin" => Ok(Self::Builtin),
            "trusted_proxy" => Ok(Self::TrustedProxy),
            "hybrid" => Ok(Self::Hybrid),
            _ => Err(ProxyConfigError::InvalidAuthMode(raw.to_owned())),
        }
    }

    /// True when CIDR-verified reverse-proxy headers may authenticate requests.
    #[must_use]
    pub const fn accepts_proxy_header(self) -> bool {
        matches!(self, Self::TrustedProxy | Self::Hybrid)
    }

    /// True when `flasharr_session` cookies may authenticate requests.
    #[must_use]
    pub const fn accepts_local_session(self) -> bool {
        matches!(self, Self::Builtin | Self::Hybrid)
    }

    /// True when `X-Api-Key` or `Authorization: Bearer` headers may authenticate requests.
    #[must_use]
    pub const fn accepts_api_key(self) -> bool {
        matches!(self, Self::Builtin | Self::Hybrid)
    }
}

/// Errors while parsing M10 proxy authentication settings.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum ProxyConfigError {
    #[error("FLASHARR_AUTH_MODE must be builtin, trusted_proxy, or hybrid, got {0:?}")]
    InvalidAuthMode(String),
    #[error("FLASHARR_PROXY_USER_HEADER must be a valid HTTP header name, got {0:?}")]
    InvalidProxyHeader(String),
    #[error("FLASHARR_TRUSTED_PROXIES entries must be IPv4/IPv6 addresses or CIDRs, got {0:?}")]
    InvalidTrustedProxy(String),
}

/// An IPv4 or IPv6 CIDR network block (host addresses use `/32` or `/128`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IpCidr {
    V4 { network: u32, prefix_len: u8 },
    V6 { network: u128, prefix_len: u8 },
}

impl IpCidr {
    /// Parses an IPv4/IPv6 address or `addr/prefix` CIDR block.
    pub fn parse(raw: &str) -> Result<Self, ProxyConfigError> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Err(ProxyConfigError::InvalidTrustedProxy(raw.to_owned()));
        }
        match trimmed.split_once('/') {
            Some((addr_part, prefix_part)) => Self::parse_with_prefix(raw, addr_part, prefix_part),
            None => {
                let ip = trimmed
                    .parse::<IpAddr>()
                    .map_err(|_| ProxyConfigError::InvalidTrustedProxy(raw.to_owned()))?;
                Ok(Self::from_host(ip))
            }
        }
    }

    /// Builds a single-host CIDR (`/32` for IPv4, `/128` for IPv6).
    #[must_use]
    pub fn from_host(ip: IpAddr) -> Self {
        match ip {
            IpAddr::V4(v4) => Self::V4 {
                network: u32::from(v4),
                prefix_len: 32,
            },
            IpAddr::V6(v6) => Self::V6 {
                network: u128::from(v6),
                prefix_len: 128,
            },
        }
    }

    fn parse_with_prefix(
        original: &str,
        addr_part: &str,
        prefix_part: &str,
    ) -> Result<Self, ProxyConfigError> {
        if prefix_part.is_empty() || !prefix_part.bytes().all(|b| b.is_ascii_digit()) {
            return Err(ProxyConfigError::InvalidTrustedProxy(original.to_owned()));
        }
        let prefix_len = prefix_part
            .parse::<u8>()
            .map_err(|_| ProxyConfigError::InvalidTrustedProxy(original.to_owned()))?;
        let ip = addr_part
            .parse::<IpAddr>()
            .map_err(|_| ProxyConfigError::InvalidTrustedProxy(original.to_owned()))?;
        match ip {
            IpAddr::V4(v4) if prefix_len <= 32 => Ok(Self::V4 {
                network: u32::from(v4) & ipv4_mask(prefix_len),
                prefix_len,
            }),
            IpAddr::V6(v6) if prefix_len <= 128 => Ok(Self::V6 {
                network: u128::from(v6) & ipv6_mask(prefix_len),
                prefix_len,
            }),
            _ => Err(ProxyConfigError::InvalidTrustedProxy(original.to_owned())),
        }
    }

    /// True when `ip` falls inside this CIDR block (supporting IPv4-mapped IPv6 peers).
    #[must_use]
    pub fn contains(self, ip: IpAddr) -> bool {
        match self {
            Self::V4 {
                network,
                prefix_len,
            } => {
                let candidate = match ip {
                    IpAddr::V4(v4) => Some(v4),
                    IpAddr::V6(v6) => v6.to_ipv4_mapped(),
                };
                candidate.is_some_and(|v4| (u32::from(v4) & ipv4_mask(prefix_len)) == network)
            }
            Self::V6 {
                network,
                prefix_len,
            } => match ip {
                IpAddr::V6(v6) => (u128::from(v6) & ipv6_mask(prefix_len)) == network,
                IpAddr::V4(_) => false,
            },
        }
    }

    /// Returns the exact host `IpAddr` when this CIDR is a `/32` (IPv4) or `/128` (IPv6).
    #[must_use]
    pub fn single_ip(self) -> Option<IpAddr> {
        match self {
            Self::V4 {
                network,
                prefix_len: 32,
            } => Some(IpAddr::V4(Ipv4Addr::from(network))),
            Self::V6 {
                network,
                prefix_len: 128,
            } => Some(IpAddr::V6(Ipv6Addr::from(network))),
            _ => None,
        }
    }
}

impl fmt::Display for IpCidr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::V4 {
                network,
                prefix_len,
            } => write!(f, "{}/{prefix_len}", Ipv4Addr::from(network)),
            Self::V6 {
                network,
                prefix_len,
            } => write!(f, "{}/{prefix_len}", Ipv6Addr::from(network)),
        }
    }
}

impl FromStr for IpCidr {
    type Err = ProxyConfigError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
    }
}

const fn ipv4_mask(prefix_len: u8) -> u32 {
    if prefix_len == 0 {
        0
    } else {
        u32::MAX << (32 - prefix_len as u32)
    }
}

const fn ipv6_mask(prefix_len: u8) -> u128 {
    if prefix_len == 0 {
        0
    } else {
        u128::MAX << (128 - prefix_len as u32)
    }
}

/// Parses a comma-separated list of IPv4/IPv6 addresses and CIDRs.
pub fn parse_trusted_proxy_cidrs(raw: &str) -> Result<Vec<IpCidr>, ProxyConfigError> {
    raw.split(',')
        .map(str::trim)
        .filter(|entry| !entry.is_empty())
        .map(IpCidr::parse)
        .collect()
}

/// Optional request extension supplying the direct peer IP in unit/router tests
/// when [`ConnectInfo<SocketAddr>`] is not attached.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PeerIp(pub IpAddr);

/// Request extension inserted when [`super::auth_layer::require_session`]
/// authenticates a caller through a CIDR-verified reverse-proxy header.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProxyAuthenticatedUser {
    pub username: String,
}

/// Verified reverse-proxy identity resolved to the owner [`SessionUser`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProxyIdentity {
    pub user: SessionUser,
    pub username: String,
}

/// Runtime configuration for M10 Trusted Reverse-Proxy / Authelia SSO (`ADR-0015`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProxyAuthConfig {
    auth_mode: AuthMode,
    proxy_user_header: String,
    header_name: HeaderName,
    trusted_proxies: Vec<IpCidr>,
}

impl Default for ProxyAuthConfig {
    fn default() -> Self {
        Self {
            auth_mode: AuthMode::Builtin,
            proxy_user_header: DEFAULT_PROXY_USER_HEADER.to_owned(),
            header_name: HeaderName::from_static("remote-user"),
            trusted_proxies: Vec::new(),
        }
    }
}

impl ProxyAuthConfig {
    /// Creates a configuration with the default `Remote-User` header.
    #[must_use]
    pub fn new(auth_mode: AuthMode, trusted_proxies: Vec<IpCidr>) -> Self {
        Self {
            auth_mode,
            trusted_proxies,
            ..Self::default()
        }
    }

    /// Overrides the reverse-proxy identity header name (for example `X-Forwarded-User`).
    pub fn with_user_header(mut self, raw: &str) -> Result<Self, ProxyConfigError> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Err(ProxyConfigError::InvalidProxyHeader(raw.to_owned()));
        }
        let parsed = HeaderName::from_bytes(trimmed.as_bytes())
            .map_err(|_| ProxyConfigError::InvalidProxyHeader(raw.to_owned()))?;
        self.proxy_user_header = trimmed.to_owned();
        self.header_name = parsed;
        Ok(self)
    }

    /// Reads `FLASHARR_AUTH_MODE`, `FLASHARR_PROXY_USER_HEADER`, and
    /// `FLASHARR_TRUSTED_PROXIES` from the process environment.
    pub fn from_env() -> Result<Self, ProxyConfigError> {
        Self::from_lookup(|name| env::var(name).ok())
    }

    /// Builds [`ProxyAuthConfig`] from any environment lookup closure.
    pub fn from_lookup(lookup: impl Fn(&str) -> Option<String>) -> Result<Self, ProxyConfigError> {
        let auth_mode = match lookup(AUTH_MODE_VAR) {
            Some(raw) => AuthMode::parse_mode(&raw)?,
            None => AuthMode::Builtin,
        };
        let trusted_proxies = match lookup(TRUSTED_PROXIES_VAR) {
            Some(raw) => parse_trusted_proxy_cidrs(&raw)?,
            None => Vec::new(),
        };
        let mut config = Self::new(auth_mode, trusted_proxies);
        if let Some(raw) = lookup(PROXY_USER_HEADER_VAR) {
            if !raw.trim().is_empty() {
                config = config.with_user_header(&raw)?;
            }
        }
        Ok(config)
    }

    #[must_use]
    pub const fn auth_mode(&self) -> AuthMode {
        self.auth_mode
    }

    #[must_use]
    pub fn proxy_user_header(&self) -> &str {
        &self.proxy_user_header
    }

    #[must_use]
    pub fn trusted_proxies(&self) -> &[IpCidr] {
        &self.trusted_proxies
    }

    /// True only when proxy headers are active AND at least one trusted CIDR exists.
    #[must_use]
    pub fn trusted_proxy_enabled(&self) -> bool {
        self.auth_mode.accepts_proxy_header() && !self.trusted_proxies.is_empty()
    }

    /// True when `peer` is present and matches at least one configured trusted CIDR.
    /// Always `false` (fail-closed) when `trusted_proxies` is empty or `peer` is `None`.
    #[must_use]
    pub fn is_trusted_peer(&self, peer: Option<IpAddr>) -> bool {
        let Some(ip) = peer else {
            return false;
        };
        !self.trusted_proxies.is_empty()
            && self.trusted_proxies.iter().any(|cidr| cidr.contains(ip))
    }

    /// Enforces the Strict Zero-Spoof Security Rule on a request's peer IP and headers.
    pub fn authenticate_proxy_header(
        &self,
        peer: Option<IpAddr>,
        headers: &HeaderMap,
    ) -> Option<ProxyIdentity> {
        if !self.auth_mode.accepts_proxy_header() {
            return None;
        }
        let has_header = headers.contains_key(&self.header_name);
        if self.trusted_proxies.is_empty() {
            if has_header {
                tracing::warn!(
                    mode = self.auth_mode.as_str(),
                    header = %self.proxy_user_header,
                    "ignoring proxy auth header because FLASHARR_TRUSTED_PROXIES is empty"
                );
            }
            return None;
        }
        if !self.is_trusted_peer(peer) {
            if has_header {
                tracing::warn!(
                    ?peer,
                    header = %self.proxy_user_header,
                    "ignoring spoofed proxy auth header from untrusted peer"
                );
            }
            return None;
        }
        let username = self.extract_valid_username(headers)?;
        Some(ProxyIdentity {
            user: SessionUser {
                user_id: OWNER_USER_ID,
                role: UserRole::Admin,
            },
            username,
        })
    }

    fn extract_valid_username(&self, headers: &HeaderMap) -> Option<String> {
        let mut values = headers.get_all(&self.header_name).iter();
        let first = values.next()?;
        if values.next().is_some() {
            tracing::warn!(
                header = %self.proxy_user_header,
                "rejecting duplicate proxy auth headers"
            );
            return None;
        }
        let raw = first.to_str().ok()?;
        let trimmed = raw.trim();
        if trimmed.is_empty()
            || trimmed.len() > MAX_PROXY_USERNAME_LEN
            || !is_printable_token(trimmed)
        {
            tracing::warn!(
                header = %self.proxy_user_header,
                value_len = trimmed.len(),
                "rejecting malformed proxy auth header value"
            );
            return None;
        }
        Some(trimmed.to_owned())
    }
}

/// Direct TCP peer IP from [`ConnectInfo<SocketAddr>`] or test [`PeerIp`] extension.
///
/// Forwarded headers (`X-Forwarded-For`, `X-Real-IP`) are NEVER consulted here,
/// preventing untrusted callers from spoofing a trusted proxy IP.
pub fn request_peer_ip<B>(request: &Request<B>) -> Option<IpAddr> {
    request
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|ConnectInfo(addr)| addr.ip())
        .or_else(|| request.extensions().get::<PeerIp>().map(|PeerIp(ip)| *ip))
        .or_else(|| request.extensions().get::<SocketAddr>().map(SocketAddr::ip))
        .or_else(|| request.extensions().get::<IpAddr>().copied())
}

/// Extracts a header-based API key (`X-Api-Key` or `Authorization: Bearer <key>`).
///
/// Query-parameter keys (`?apikey=...`) are never accepted on `/api/*` (`B-SEC-09`).
/// Duplicate headers are rejected to prevent header smuggling.
pub fn extract_api_key_header(headers: &HeaderMap) -> Option<&str> {
    if headers.contains_key("x-api-key") {
        let value = single_header_str(headers, "x-api-key")?;
        let trimmed = value.trim();
        return (!trimmed.is_empty() && is_printable_token(trimmed)).then_some(trimmed);
    }
    let auth = single_header_str(headers, header::AUTHORIZATION.as_str())?;
    parse_bearer_token(auth)
}

fn single_header_str<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    let mut values = headers.get_all(name).iter();
    let first = values.next()?;
    if values.next().is_some() {
        return None;
    }
    first.to_str().ok()
}

fn parse_bearer_token(raw: &str) -> Option<&str> {
    let trimmed = raw.trim();
    let prefix = trimmed.get(..6)?;
    if !prefix.eq_ignore_ascii_case("bearer") {
        return None;
    }
    let rest = trimmed.get(6..)?;
    if !rest.starts_with(char::is_whitespace) {
        return None;
    }
    let token = rest.trim();
    (!token.is_empty() && is_printable_token(token)).then_some(token)
}

fn is_printable_token(value: &str) -> bool {
    value.chars().all(|ch| ch.is_ascii_graphic())
}

#[cfg(test)]
mod tests {
    use std::{collections::HashSet, sync::Arc};

    use axum::{
        body::{to_bytes, Body},
        http::{Method, StatusCode},
        Router,
    };
    use flasharr_core::{
        app::auth::{AuthPorts, AuthService, SessionPolicy},
        domain::Timestamp,
        testing::{FakeClock, InMemorySecretStore, InMemorySessionRepo, InMemoryUserRepo},
    };
    use serde_json::{json, Value};
    use tower::ServiceExt;

    use super::*;
    use crate::http::{
        api_entries, api_router, auth_adapters::AuthSessions, auth_layer::is_public,
        client::ClientOptions, state::AppState,
    };

    const PASSWORD: &str = "a-very-strong-test-password";

    struct Harness {
        router: Router,
        session_cookie: String,
        api_key: String,
    }

    async fn harness(proxy_cfg: ProxyAuthConfig) -> Harness {
        let ports = AuthPorts {
            users: Arc::new(InMemoryUserRepo::new()),
            sessions: Arc::new(InMemorySessionRepo::new()),
            secrets: Arc::new(InMemorySecretStore::new()),
            clock: Arc::new(FakeClock::new(Timestamp(1_000_000))),
        };
        let auth = Arc::new(AuthService::new(ports, SessionPolicy::default()));
        let setup = auth.setup("admin", PASSWORD).await.unwrap();
        let session_cookie = format!("flasharr_session={}", setup.session.token.expose());
        let api_key = setup.api_key.expose().to_owned();
        let sessions = Arc::new(AuthSessions(Arc::clone(&auth)));
        let state = AppState::new(sessions, vec!["auth".into()])
            .with_auth(auth, ClientOptions::default())
            .with_proxy_auth(proxy_cfg);
        Harness {
            router: api_router(state),
            session_cookie,
            api_key,
        }
    }

    fn cidrs(list: &[&str]) -> Vec<IpCidr> {
        list.iter().map(|raw| IpCidr::parse(raw).unwrap()).collect()
    }

    async fn send_req(
        router: &Router,
        method: Method,
        uri: &str,
        peer: Option<&str>,
        headers: &[(&str, &str)],
    ) -> (StatusCode, Value) {
        let mut builder = Request::builder().method(method).uri(uri);
        for (name, value) in headers {
            builder = builder.header(*name, *value);
        }
        let mut req = builder
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from("{}"))
            .unwrap();
        if let Some(raw_peer) = peer {
            if let Ok(sock) = raw_peer.parse::<SocketAddr>() {
                req.extensions_mut().insert(ConnectInfo(sock));
            } else {
                let ip: IpAddr = raw_peer.parse().unwrap();
                req.extensions_mut().insert(PeerIp(ip));
            }
        }
        let resp = router.clone().oneshot(req).await.unwrap();
        let status = resp.status();
        let bytes = to_bytes(resp.into_body(), 256 * 1024).await.unwrap();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    #[test]
    fn ipv4_cidr_parsing_and_matching_covers_subnets_hosts_and_mapped_v6() {
        let subnet = IpCidr::parse("10.12.34.56/8").unwrap();
        assert_eq!(subnet.to_string(), "10.0.0.0/8");
        assert!(subnet.contains("10.255.0.1".parse().unwrap()));
        assert!(subnet.contains("::ffff:10.1.2.3".parse().unwrap()));
        assert!(!subnet.contains("11.0.0.1".parse().unwrap()));

        let host = IpCidr::parse("192.168.1.10").unwrap();
        assert_eq!(host.single_ip(), Some("192.168.1.10".parse().unwrap()));
        assert_eq!(subnet.single_ip(), None);

        let all_v4 = IpCidr::parse("0.0.0.0/0").unwrap();
        assert!(all_v4.contains("203.0.113.7".parse().unwrap()));

        for invalid in ["", "10.0.0.0/33", "10.0.0.1/-1", "10.0.0.1/+8", "not-an-ip"] {
            assert!(IpCidr::parse(invalid).is_err(), "{invalid}");
        }
    }

    #[test]
    fn ipv6_cidr_parsing_and_matching_covers_ula_documentation_and_loopback() {
        let ula = IpCidr::parse("fd00::/8").unwrap();
        assert!(ula.contains("fd12:3456::1".parse().unwrap()));
        assert!(!ula.contains("fe80::1".parse().unwrap()));

        let doc = IpCidr::parse("2001:db8::/32").unwrap();
        assert!(doc.contains("2001:db8:abcd::99".parse().unwrap()));
        assert!(!doc.contains("2001:db9::1".parse().unwrap()));

        let loopback_v4 = IpCidr::parse("127.0.0.0/8").unwrap();
        assert!(!loopback_v4.contains("::1".parse().unwrap()));
        let loopback_v6 = IpCidr::parse("::1").unwrap();
        assert!(loopback_v6.contains("::1".parse().unwrap()));
        assert_eq!(loopback_v6.single_ip(), Some("::1".parse().unwrap()));
        assert!(IpCidr::parse("::1/129").is_err());
    }

    #[tokio::test]
    async fn trusted_proxy_allows_ipv4_cidr_peer_with_valid_remote_user() {
        let cfg = ProxyAuthConfig::new(AuthMode::TrustedProxy, cidrs(&["172.16.0.0/12"]));
        let h = harness(cfg).await;
        let (status, body) = send_req(
            &h.router,
            Method::GET,
            "/api/auth/me",
            Some("172.18.0.5:41234"),
            &[("Remote-User", "alice")],
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["user"]["username"], "alice");
        assert_eq!(body["user"]["id"], OWNER_USER_ID);
    }

    #[tokio::test]
    async fn trusted_proxy_allows_ipv6_cidr_peer_and_test_peer_ip_extension() {
        let cfg = ProxyAuthConfig::new(AuthMode::TrustedProxy, cidrs(&["fd00::/8", "::1/128"]));
        let h = harness(cfg).await;
        let (status, body) = send_req(
            &h.router,
            Method::GET,
            "/api/auth/me",
            Some("[fd00::abcd]:50000"),
            &[("Remote-User", "authelia.ops")],
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["user"]["username"], "authelia.ops");

        // Also verifies direct `PeerIp` extension without `ConnectInfo<SocketAddr>`.
        let (status_ext, body_ext) = send_req(
            &h.router,
            Method::GET,
            "/api/auth/me",
            Some("::1"),
            &[("remote-user", "loopback_admin")],
        )
        .await;
        assert_eq!(status_ext, StatusCode::OK);
        assert_eq!(body_ext["user"]["username"], "loopback_admin");
    }

    #[tokio::test]
    async fn untrusted_peer_ip_remote_user_spoof_is_rejected_with_401() {
        for mode in [AuthMode::TrustedProxy, AuthMode::Hybrid] {
            let cfg = ProxyAuthConfig::new(mode, cidrs(&["10.0.0.0/8"]));
            let h = harness(cfg).await;
            let (status, body) = send_req(
                &h.router,
                Method::GET,
                "/api/auth/me",
                Some("192.168.1.99:40000"),
                &[
                    ("Remote-User", "admin"),
                    ("X-Forwarded-For", "10.0.0.2"),
                    ("X-Real-IP", "10.0.0.2"),
                ],
            )
            .await;
            assert_eq!(status, StatusCode::UNAUTHORIZED, "{mode:?}");
            assert_eq!(body["error"]["code"], "session_required", "{mode:?}");
        }
    }

    #[tokio::test]
    async fn missing_peer_ip_with_remote_user_fails_closed_with_401() {
        for mode in [AuthMode::TrustedProxy, AuthMode::Hybrid] {
            let cfg = ProxyAuthConfig::new(mode, cidrs(&["10.0.0.0/8", "::1/128"]));
            let h = harness(cfg).await;
            let (status, body) = send_req(
                &h.router,
                Method::GET,
                "/api/auth/me",
                None,
                &[("Remote-User", "admin")],
            )
            .await;
            assert_eq!(status, StatusCode::UNAUTHORIZED, "{mode:?}");
            assert_eq!(body["error"]["code"], "session_required");
        }
    }

    #[tokio::test]
    async fn empty_trusted_proxies_fails_closed_even_when_proxy_mode_is_enabled() {
        for mode in [AuthMode::TrustedProxy, AuthMode::Hybrid] {
            let cfg = ProxyAuthConfig::new(mode, Vec::new());
            assert!(!cfg.trusted_proxy_enabled());
            let h = harness(cfg).await;
            let (status, body) = send_req(
                &h.router,
                Method::GET,
                "/api/auth/me",
                Some("127.0.0.1:40000"),
                &[("Remote-User", "admin")],
            )
            .await;
            assert_eq!(status, StatusCode::UNAUTHORIZED, "{mode:?}");
            assert_eq!(body["error"]["code"], "session_required");
        }
    }

    #[tokio::test]
    async fn custom_proxy_user_header_x_forwarded_user_is_enforced() {
        let cfg = ProxyAuthConfig::new(AuthMode::TrustedProxy, cidrs(&["10.0.0.0/8"]))
            .with_user_header("X-Forwarded-User")
            .unwrap();
        let h = harness(cfg).await;

        let (spoof_default, _) = send_req(
            &h.router,
            Method::GET,
            "/api/auth/me",
            Some("10.1.2.3:40000"),
            &[("Remote-User", "admin")],
        )
        .await;
        assert_eq!(spoof_default, StatusCode::UNAUTHORIZED);

        let (ok_custom, body) = send_req(
            &h.router,
            Method::GET,
            "/api/auth/me",
            Some("10.1.2.3:40000"),
            &[("X-Forwarded-User", "sso_operator")],
        )
        .await;
        assert_eq!(ok_custom, StatusCode::OK);
        assert_eq!(body["user"]["username"], "sso_operator");
    }

    #[tokio::test]
    async fn empty_whitespace_internal_space_or_duplicate_proxy_headers_are_rejected() {
        let cfg = ProxyAuthConfig::new(AuthMode::TrustedProxy, cidrs(&["10.0.0.0/8"]));
        let h = harness(cfg).await;

        for bad in ["", "   ", "two words", "tab\tuser"] {
            let (status, _) = send_req(
                &h.router,
                Method::GET,
                "/api/auth/me",
                Some("10.0.0.2:40000"),
                &[("Remote-User", bad)],
            )
            .await;
            assert_eq!(status, StatusCode::UNAUTHORIZED, "{bad:?}");
        }

        let (dup_status, _) = send_req(
            &h.router,
            Method::GET,
            "/api/auth/me",
            Some("10.0.0.2:40000"),
            &[("Remote-User", "alice"), ("Remote-User", "admin")],
        )
        .await;
        assert_eq!(dup_status, StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn builtin_mode_ignores_remote_user_even_from_trusted_proxy_cidr() {
        let cfg = ProxyAuthConfig::new(AuthMode::Builtin, cidrs(&["10.0.0.0/8"]));
        assert!(!cfg.trusted_proxy_enabled());
        let h = harness(cfg).await;

        let (status, body) = send_req(
            &h.router,
            Method::GET,
            "/api/auth/me",
            Some("10.0.0.2:40000"),
            &[("Remote-User", "admin")],
        )
        .await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert_eq!(body["error"]["code"], "session_required");

        let (cookie_status, cookie_body) = send_req(
            &h.router,
            Method::GET,
            "/api/auth/me",
            Some("192.168.1.50:40000"),
            &[("Cookie", &h.session_cookie)],
        )
        .await;
        assert_eq!(cookie_status, StatusCode::OK);
        assert_eq!(cookie_body["user"]["username"], "admin");
    }

    #[tokio::test]
    async fn trusted_proxy_mode_rejects_local_session_cookie_and_api_key_without_proxy() {
        let cfg = ProxyAuthConfig::new(AuthMode::TrustedProxy, cidrs(&["10.0.0.0/8"]));
        let h = harness(cfg).await;

        let (cookie_status, _) = send_req(
            &h.router,
            Method::GET,
            "/api/auth/me",
            Some("10.0.0.2:40000"),
            &[("Cookie", &h.session_cookie)],
        )
        .await;
        assert_eq!(cookie_status, StatusCode::UNAUTHORIZED);

        let (key_status, _) = send_req(
            &h.router,
            Method::GET,
            "/api/auth/me",
            Some("10.0.0.2:40000"),
            &[("X-Api-Key", &h.api_key)],
        )
        .await;
        assert_eq!(key_status, StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn hybrid_mode_falls_back_to_valid_session_cookie_when_peer_is_untrusted() {
        let cfg = ProxyAuthConfig::new(AuthMode::Hybrid, cidrs(&["10.0.0.0/8"]));
        let h = harness(cfg).await;

        // Untrusted LAN peer spoofs `Remote-User: attacker`, but carries a valid
        // `flasharr_session` cookie -> spoofed header is ignored, cookie succeeds!
        let (status, body) = send_req(
            &h.router,
            Method::GET,
            "/api/auth/me",
            Some("192.168.1.77:40000"),
            &[("Remote-User", "attacker"), ("Cookie", &h.session_cookie)],
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["user"]["username"], "admin");

        let (cfg_status, cfg_body) = send_req(
            &h.router,
            Method::GET,
            "/api/auth/config",
            Some("192.168.1.77:40000"),
            &[("Remote-User", "attacker"), ("Cookie", &h.session_cookie)],
        )
        .await;
        assert_eq!(cfg_status, StatusCode::OK);
        assert_eq!(cfg_body["authenticated_via_proxy"], false);
    }

    #[tokio::test]
    async fn hybrid_and_builtin_accept_x_api_key_and_bearer_but_reject_query_apikey() {
        for mode in [AuthMode::Builtin, AuthMode::Hybrid] {
            let cfg = ProxyAuthConfig::new(mode, cidrs(&["10.0.0.0/8"]));
            let h = harness(cfg).await;
            let bearer = format!("Bearer {}", h.api_key);
            let lower_bearer = format!("bearer   {}  ", h.api_key);

            for hdr in [
                ("X-Api-Key", h.api_key.as_str()),
                ("Authorization", bearer.as_str()),
                ("Authorization", lower_bearer.as_str()),
            ] {
                let (status, body) = send_req(
                    &h.router,
                    Method::GET,
                    "/api/auth/me",
                    Some("192.168.1.50:40000"),
                    &[hdr],
                )
                .await;
                assert_eq!(status, StatusCode::OK, "{mode:?} {hdr:?}");
                assert_eq!(body["user"]["username"], "admin");
            }

            let query_uri = format!("/api/auth/me?apikey={}", h.api_key);
            let (q_status, _) = send_req(&h.router, Method::GET, &query_uri, None, &[]).await;
            assert_eq!(q_status, StatusCode::UNAUTHORIZED, "B-SEC-09 query key");

            let (bad_status, _) = send_req(
                &h.router,
                Method::GET,
                "/api/auth/me",
                None,
                &[("X-Api-Key", "flasharr_wrong_key")],
            )
            .await;
            assert_eq!(bad_status, StatusCode::UNAUTHORIZED);
        }
    }

    #[tokio::test]
    async fn auth_config_endpoint_reports_active_mode_and_trusted_proxy_status() {
        let cfg = ProxyAuthConfig::new(AuthMode::Hybrid, cidrs(&["172.18.0.0/16", "::1"]))
            .with_user_header("X-Forwarded-User")
            .unwrap();
        let h = harness(cfg).await;

        let (unauth, _) = send_req(&h.router, Method::GET, "/api/auth/config", None, &[]).await;
        assert_eq!(unauth, StatusCode::UNAUTHORIZED);

        let (status, body) = send_req(
            &h.router,
            Method::GET,
            "/api/auth/config",
            Some("172.18.0.9:40000"),
            &[("X-Forwarded-User", "alice")],
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            body,
            json!({
                "auth_mode": "hybrid",
                "proxy_user_header": "X-Forwarded-User",
                "trusted_proxies": ["172.18.0.0/16", "::1/128"],
                "trusted_proxy_enabled": true,
                "local_auth_enabled": true,
                "api_key_auth_enabled": true,
                "authenticated_via_proxy": true,
            })
        );
    }

    #[tokio::test]
    async fn every_mounted_api_entry_including_auth_config_obeys_public_routes() {
        let cfg = ProxyAuthConfig::default();
        let h = harness(cfg).await;
        let mut seen = HashSet::new();

        for route in api_entries() {
            assert!(
                seen.insert((route.verb, route.path)),
                "duplicate route {:?} {}",
                route.verb,
                route.path
            );
            let sample = route
                .path
                .split('/')
                .map(|seg| match seg.chars().next() {
                    Some(':' | '*') => "x",
                    _ => seg,
                })
                .collect::<Vec<_>>()
                .join("/");
            let (status, body) = send_req(&h.router, route.verb.method(), &sample, None, &[]).await;
            if is_public(route.verb, route.path) {
                assert_ne!(
                    status,
                    StatusCode::UNAUTHORIZED,
                    "{:?} {sample}",
                    route.verb
                );
            } else {
                assert_eq!(
                    status,
                    StatusCode::UNAUTHORIZED,
                    "{:?} {sample}",
                    route.verb
                );
                assert_eq!(body["error"]["code"], "session_required");
            }
        }
    }
}
