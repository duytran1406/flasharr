//! Guards for URLs the server fetches on behalf of a user or an indexer.
//!
//! Ported from the legacy `sources/torrent.rs` (its private-address check,
//! redirect planning and resolving fetch loop, rules S1-S7 of
//! `specs/torrent-debrid.md`). The pure functions plan a fetch; the
//! [`fetch_checked`] wrapper runs it: DNS is resolved first and every address
//! is checked, the connection is pinned to the checked addresses, redirects
//! are re-checked hop by hop, and the body is bounded.

use std::{net::IpAddr, net::SocketAddr, time::Duration};

use flasharr_core::domain::CoreError;
use reqwest::Url;

use super::http::same_origin;

/// The whole fetch, redirects included (`specs/torrent-debrid.md` S6).
pub const FETCH_TIMEOUT: Duration = Duration::from_secs(15);
/// Hops a redirect chain may take (S4).
pub const MAX_REDIRECTS: usize = 4;

/// True for addresses the server must never connect to on someone else's
/// behalf: private, loopback, link-local, multicast, unspecified, broadcast,
/// `0.0.0.0/8`, carrier-grade NAT `100.64.0.0/10`, benchmark `198.18.0.0/15`,
/// reserved `240.0.0.0/4`, and the IPv6 equivalents, including the prefixes
/// that embed IPv4 (`::ffff:0:0/96`, `64:ff9b::/96`, `2002::/16`).
pub fn is_disallowed_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => {
            let [a, b, ..] = ip.octets();
            ip.is_private()
                || ip.is_loopback()
                || ip.is_link_local()
                || ip.is_multicast()
                || ip.is_unspecified()
                || ip.is_broadcast()
                || a == 0
                || (a == 100 && (64..=127).contains(&b))
                || (a == 198 && (18..=19).contains(&b))
                || a >= 240
        }
        IpAddr::V6(ip) => {
            if let Some(mapped) = ip.to_ipv4_mapped() {
                return is_disallowed_ip(IpAddr::V4(mapped));
            }
            let segments = ip.segments();
            let first = segments[0];
            if is_ipv4_translated(&ip) || first == 0x2002 {
                return true;
            }
            ip.is_loopback()
                || ip.is_multicast()
                || ip.is_unspecified()
                || (first & 0xfe00) == 0xfc00
                || (first & 0xffc0) == 0xfe80
        }
    }
}

/// `64:ff9b::/96` embeds an IPv4 address in the last 32 bits.
fn is_ipv4_translated(ip: &std::net::Ipv6Addr) -> bool {
    let segments = ip.segments();
    let embedded = std::net::Ipv4Addr::new(
        (segments[6] >> 8) as u8,
        segments[6] as u8,
        (segments[7] >> 8) as u8,
        segments[7] as u8,
    );
    segments[..6] == [0x0064, 0xff9b, 0, 0, 0, 0] && is_disallowed_ip(IpAddr::V4(embedded))
}

/// Rejects a host whose resolved addresses include a disallowed one, or that
/// resolved to nothing.
pub fn check_resolved(ips: impl IntoIterator<Item = IpAddr>) -> Result<(), CoreError> {
    let mut found = false;
    for ip in ips {
        found = true;
        if is_disallowed_ip(ip) {
            return Err(CoreError::invalid(
                "redirect rejected: target is a private address",
            ));
        }
    }
    if found {
        Ok(())
    } else {
        Err(CoreError::invalid(
            "redirect rejected: the target host did not resolve",
        ))
    }
}

/// Where a redirect may go and whether credentials go with it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RedirectPlan {
    pub url: Url,
    /// True only for a hop within the origin that holds the credentials.
    pub forward_credentials: bool,
}

/// Decides whether a redirect from a request made with credentials for
/// `credential_origin` may be followed.
///
/// - The target must be http or https, without user info.
/// - A same-origin hop keeps the credentials.
/// - A cross-origin hop is allowed only when `allow_cross_origin` is set, only
///   to https, and without credentials: an `apikey` query parameter is removed.
pub fn plan_redirect(
    credential_origin: &Url,
    target: &str,
    allow_cross_origin: bool,
) -> Result<RedirectPlan, CoreError> {
    let reject = |reason: &str| CoreError::invalid(format!("redirect rejected: {reason}"));
    let mut url = Url::parse(target).map_err(|_| reject("target is not a URL"))?;
    if !url.username().is_empty() || url.password().is_some() {
        return Err(reject("target carries user info"));
    }
    match url.scheme() {
        "http" | "https" => {}
        "magnet" => return Err(reject("target is a magnet link")),
        _ => return Err(reject("target scheme is not http or https")),
    }
    let forward_credentials = same_origin(credential_origin, &url);
    if !forward_credentials {
        if !allow_cross_origin {
            return Err(reject("target is on another origin"));
        }
        if url.scheme() != "https" {
            return Err(reject("cross-origin target is not https"));
        }
        let kept: Vec<(String, String)> = url
            .query_pairs()
            .filter(|(key, _)| !key.eq_ignore_ascii_case("apikey"))
            .map(|(key, value)| (key.into_owned(), value.into_owned()))
            .collect();
        url.query_pairs_mut().clear().extend_pairs(kept);
        if url.query() == Some("") {
            url.set_query(None);
        }
    }
    if url.host_str().is_none() {
        return Err(reject("target has no host"));
    }
    Ok(RedirectPlan {
        url,
        forward_credentials,
    })
}

/// How a [`fetch_checked`] call may behave (`specs/torrent-debrid.md` S1-S6).
#[derive(Debug, Clone)]
pub struct FetchPolicy<'a> {
    /// The one origin whose private addresses are allowed: the configured
    /// indexer host itself (S3). `None` means every address must be public.
    pub allow_private_origin: Option<&'a Url>,
    /// Whether a redirect may leave the origin (S5). Credentials never follow it.
    pub allow_cross_origin: bool,
    /// Sent as `X-Api-Key` on same-origin hops only.
    pub api_key: Option<&'a str>,
    /// The body limit; also checked against `Content-Length` (S6).
    pub max_bytes: u64,
    /// Content types accepted when the response names one (S6).
    pub content_types: &'a [&'a str],
}

/// A body read to the end, and where it finally came from.
#[derive(Debug, Clone)]
pub struct Fetched {
    pub bytes: Vec<u8>,
    pub url: Url,
}

/// Fetches `url` through the guard: resolves first, checks every address,
/// pins the connection to the checked ones, follows at most
/// [`MAX_REDIRECTS`] redirects with the rules of [`plan_redirect`], and bounds
/// the body and the whole call.
pub async fn fetch_checked(url: &str, policy: &FetchPolicy<'_>) -> Result<Fetched, CoreError> {
    tokio::time::timeout(FETCH_TIMEOUT, fetch_inner(url, policy))
        .await
        .map_err(|_| CoreError::transient("fetch timed out"))?
}

/// One request, never following it: the address is checked and pinned like a
/// fetch, and a redirect answers its `Location` instead of a body.
///
/// Used to read where an indexer's download url points without downloading
/// what it points at (B-EMU-NEW-1: a `301 Location: magnet:…` carries the
/// info hash, and a magnet has no body to fetch).
pub async fn peek_location(url: &str, policy: &FetchPolicy<'_>) -> Result<Option<Url>, CoreError> {
    let peek = async {
        let target =
            Url::parse(url).map_err(|_| CoreError::invalid("fetch rejected: not a URL"))?;
        ensure_http(&target)?;
        let pin = Pin::resolve(&target, policy.allow_private_origin).await?;
        let response = send(&(target.clone(), pin), policy, true).await?;
        if !response.status().is_redirection() {
            return Ok(None);
        }
        let location = response
            .headers()
            .get(reqwest::header::LOCATION)
            .and_then(|value| value.to_str().ok())
            .ok_or_else(|| CoreError::invalid("redirect rejected: no location"))?;
        target
            .join(location)
            .map(Some)
            .map_err(|_| CoreError::invalid("redirect rejected: bad location"))
    };
    tokio::time::timeout(FETCH_TIMEOUT, peek)
        .await
        .map_err(|_| CoreError::transient("fetch timed out"))?
}

async fn fetch_inner(url: &str, policy: &FetchPolicy<'_>) -> Result<Fetched, CoreError> {
    let initial = Url::parse(url).map_err(|_| CoreError::invalid("fetch rejected: not a URL"))?;
    ensure_http(&initial)?;
    let pin = Pin::resolve(&initial, policy.allow_private_origin).await?;
    let mut current = (initial.clone(), pin);
    let mut forward_credentials = true;
    for hop in 0..=MAX_REDIRECTS {
        let response = send(&current, policy, forward_credentials).await?;
        if !response.status().is_redirection() {
            return read_body(response, current.0, policy).await;
        }
        if hop == MAX_REDIRECTS {
            return Err(CoreError::invalid("redirect rejected: too many hops"));
        }
        let location = response
            .headers()
            .get(reqwest::header::LOCATION)
            .and_then(|value| value.to_str().ok())
            .ok_or_else(|| CoreError::invalid("redirect rejected: no location"))?;
        let target = current
            .0
            .join(location)
            .map_err(|_| CoreError::invalid("redirect rejected: bad location"))?;
        let plan = plan_redirect(&initial, target.as_str(), policy.allow_cross_origin)?;
        let pin = if plan.forward_credentials {
            current.1
        } else {
            Pin::resolve(&plan.url, None).await?
        };
        forward_credentials = plan.forward_credentials;
        current = (plan.url, pin);
    }
    Err(CoreError::invalid("redirect rejected: too many hops"))
}

fn ensure_http(url: &Url) -> Result<(), CoreError> {
    if !matches!(url.scheme(), "http" | "https") {
        return Err(CoreError::invalid("fetch rejected: not http or https"));
    }
    if url.host_str().is_none() {
        return Err(CoreError::invalid("fetch rejected: no host"));
    }
    Ok(())
}

/// The resolved addresses a host is pinned to, or `None` for an allowed
/// private origin, which keeps its existing connection target.
#[derive(Debug, Clone)]
struct Pin(Option<(String, Vec<SocketAddr>)>);

impl Pin {
    async fn resolve(url: &Url, allowed_private: Option<&Url>) -> Result<Self, CoreError> {
        let host = url
            .host_str()
            .ok_or_else(|| CoreError::invalid("fetch rejected: no host"))?
            .to_owned();
        let port = url.port_or_known_default().unwrap_or(443);
        let addrs = resolve(&host, port).await?;
        if !allowed_private.is_some_and(|origin| same_origin(origin, url)) {
            check_resolved(addrs.iter().map(SocketAddr::ip))?;
        }
        Ok(Self(Some((host, addrs))))
    }
}

/// Resolves a host to its addresses, so the OS cannot answer a second,
/// different time before the connection.
pub async fn resolve(host: &str, port: u16) -> Result<Vec<SocketAddr>, CoreError> {
    let addrs: Vec<SocketAddr> = tokio::net::lookup_host((host, port))
        .await
        .map_err(|_| CoreError::invalid("fetch rejected: the host did not resolve"))?
        .collect();
    if addrs.is_empty() {
        return Err(CoreError::invalid(
            "fetch rejected: the host did not resolve",
        ));
    }
    Ok(addrs)
}

async fn send(
    (url, pin): &(Url, Pin),
    policy: &FetchPolicy<'_>,
    forward_credentials: bool,
) -> Result<reqwest::Response, CoreError> {
    let mut builder = reqwest::Client::builder().redirect(reqwest::redirect::Policy::none());
    if let Some((host, addrs)) = &pin.0 {
        builder = builder.resolve_to_addrs(host, addrs);
    }
    let client = builder
        .build()
        .map_err(|_| CoreError::permanent("cannot build the fetch HTTP client"))?;
    let mut request = client.get(url.clone());
    if forward_credentials {
        if let Some(key) = policy.api_key {
            request = request.header("X-Api-Key", key);
        }
    }
    request
        .send()
        .await
        .map_err(|error| super::http::transport_error("indexer", "the fetch", &error))
}

async fn read_body(
    response: reqwest::Response,
    url: Url,
    policy: &FetchPolicy<'_>,
) -> Result<Fetched, CoreError> {
    if !response.status().is_success() {
        return Err(CoreError::unavailable(format!(
            "the fetch answered HTTP {}",
            response.status().as_u16()
        )));
    }
    if let Some(content_type) = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
    {
        let kind = content_type.split(';').next().unwrap_or("").trim();
        if !policy.content_types.is_empty() && !policy.content_types.contains(&kind) {
            return Err(CoreError::invalid(
                "the fetch answered an unexpected content type",
            ));
        }
    }
    if response
        .content_length()
        .is_some_and(|size| size > policy.max_bytes)
    {
        return Err(CoreError::invalid("the fetch body is too large"));
    }
    let mut bytes = Vec::new();
    let mut response = response;
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| CoreError::unavailable("the fetch body could not be read"))?
    {
        if bytes.len().saturating_add(chunk.len()) as u64 > policy.max_bytes {
            return Err(CoreError::invalid("the fetch body is too large"));
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(Fetched { bytes, url })
}

/// Policy controlling which hosts [`AntiRebindResolver`] permits after DNS lookup.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum DnsGuardPolicy {
    /// Reject every internal hostname and any DNS result containing a disallowed IP.
    #[default]
    StrictPublic,
    /// Permit exact lowercase hostnames/IP literals in the list (e.g. homelab LAN
    /// services like Dubarr, Jellyfin, qBittorrent, Prowlarr) while enforcing
    /// [`Self::StrictPublic`] for every other host.
    AllowOrigins(Vec<String>),
}

impl DnsGuardPolicy {
    /// Creates an allowlist policy from hostnames or IP strings, normalizing to lowercase.
    pub fn allow_hosts(hosts: impl IntoIterator<Item = impl Into<String>>) -> Self {
        let normalized = hosts
            .into_iter()
            .map(|h| normalize_host(&h.into()))
            .filter(|h| !h.is_empty())
            .collect();
        Self::AllowOrigins(normalized)
    }

    /// True when `raw_host` is explicitly allowlisted.
    pub fn is_allowlisted(&self, raw_host: &str) -> bool {
        let host = normalize_host(raw_host);
        match self {
            Self::StrictPublic => false,
            Self::AllowOrigins(list) => list.iter().any(|allowed| allowed == &host),
        }
    }
}

fn normalize_host(raw_host: &str) -> String {
    raw_host
        .trim()
        .trim_start_matches('[')
        .trim_end_matches(']')
        .trim_end_matches('.')
        .to_ascii_lowercase()
}

/// True for internal/metadata hostnames that must never be contacted on public paths.
pub fn is_blocked_hostname(raw_host: &str) -> bool {
    let h = normalize_host(raw_host);
    h.is_empty()
        || h == "localhost"
        || h.ends_with(".localhost")
        || h.ends_with(".local")
        || h.ends_with(".internal")
        || h == "metadata"
        || h == "metadata.google.internal"
}

/// Custom `reqwest::dns::Resolve` preventing SSRF and DNS rebinding right before TCP connect.
#[derive(Debug, Clone)]
pub struct AntiRebindResolver {
    policy: DnsGuardPolicy,
}

impl Default for AntiRebindResolver {
    fn default() -> Self {
        Self::new(DnsGuardPolicy::StrictPublic)
    }
}

impl AntiRebindResolver {
    /// Creates a resolver enforcing `policy`.
    pub fn new(policy: DnsGuardPolicy) -> Self {
        Self { policy }
    }

    /// Validates a literal IP against the resolver policy.
    pub fn check_host_ip(&self, host: &str, ip: IpAddr) -> Result<(), std::io::Error> {
        if self.policy.is_allowlisted(host) {
            return Ok(());
        }
        if is_disallowed_ip(ip) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                format!("SSRF/rebind blocked non-global IP for {host}"),
            ));
        }
        Ok(())
    }
}

impl reqwest::dns::Resolve for AntiRebindResolver {
    fn resolve(&self, name: hyper::client::connect::dns::Name) -> reqwest::dns::Resolving {
        let host = normalize_host(name.as_str());
        let policy = self.policy.clone();

        Box::pin(async move {
            let allowlisted = policy.is_allowlisted(&host);
            if !allowlisted && is_blocked_hostname(&host) {
                return Err(Box::new(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    format!("SSRF blocked internal hostname: {host}"),
                ))
                    as Box<dyn std::error::Error + Send + Sync>);
            }

            if let Ok(ip) = host.parse::<IpAddr>() {
                if !allowlisted && is_disallowed_ip(ip) {
                    return Err(Box::new(std::io::Error::new(
                        std::io::ErrorKind::PermissionDenied,
                        format!("SSRF blocked non-global IP: {ip}"),
                    ))
                        as Box<dyn std::error::Error + Send + Sync>);
                }
                let addrs: reqwest::dns::Addrs = Box::new(std::iter::once(SocketAddr::new(ip, 0)));
                return Ok(addrs);
            }

            let resolved: Vec<SocketAddr> = tokio::net::lookup_host((host.as_str(), 0u16))
                .await
                .map_err(|err| {
                    Box::new(std::io::Error::other(format!(
                        "DNS resolution failed for {host}: {err}"
                    ))) as Box<dyn std::error::Error + Send + Sync>
                })?
                .collect();

            if resolved.is_empty() {
                return Err(Box::new(std::io::Error::new(
                    std::io::ErrorKind::NotFound,
                    format!("DNS returned no addresses for {host}"),
                ))
                    as Box<dyn std::error::Error + Send + Sync>);
            }

            if !allowlisted {
                for addr in &resolved {
                    if is_disallowed_ip(addr.ip()) {
                        return Err(Box::new(std::io::Error::new(
                            std::io::ErrorKind::PermissionDenied,
                            format!("SSRF/rebind blocked non-global IP for {host}"),
                        ))
                            as Box<dyn std::error::Error + Send + Sync>);
                    }
                }
            }

            let addrs: reqwest::dns::Addrs = Box::new(resolved.into_iter());
            Ok(addrs)
        })
    }
}
