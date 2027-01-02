//! Direct HTTP/HTTPS & generic debrid [`LinkResolver`] (`KR3.4`).
//!
//! Resolves `Locator::HostedFile` HTTP/HTTPS links into [`DirectLink`]s for
//! `flasharr-engine`, yielding `fshare.vn` domains to `FshareResolver` and
//! non-HTTP schemes (`magnet:`, `prowlarr:`, etc.) to torrent/indexer paths.

use std::{
    collections::{HashMap, VecDeque},
    net::SocketAddr,
    sync::{Mutex, PoisonError},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use async_trait::async_trait;
use flasharr_core::{
    domain::{CoreError, Locator, ProviderId, SensitiveUrl, Timestamp},
    ports::{DirectLink, LinkResolver, ResolveOutcome, Secret},
};
use reqwest::{
    header::{self, HeaderMap, HeaderName, HeaderValue},
    Method, Response, StatusCode, Url,
};

use crate::common::{http, net_guard};

use super::{
    filename::{extract_filename, parse_content_disposition, sanitize_filename},
    throttle::{self, HostThrottle},
};

/// Default [`ProviderId`] used by [`HttpHostResolver::direct_default`].
pub const DEFAULT_PROVIDER_ID: &str = "http_host";
/// Assumed freshness window of a resolved HTTP/debrid link before refresh.
pub const LINK_LIFETIME: Duration = Duration::from_secs(6 * 60 * 60);

const PROVIDER: &str = "Direct HTTP";
const USER_AGENT: &str = concat!("Flasharr/", env!("CARGO_PKG_VERSION"));
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const DEFAULT_RETRY_AFTER: Duration = Duration::from_secs(60);
const REMEMBERED_LINKS: usize = 1_000;
const MAX_UNRESTRICT_BODY_BYTES: usize = 256 * 1024;
const HTML_SNIFF_BYTES: usize = 256;

/// Controls which IP ranges [`HttpHostResolver`] permits after DNS resolution.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum SsrfPolicy {
    /// Reject all private, loopback, link-local, and special-use IPs (default).
    #[default]
    Strict,
    /// Allow private IPs only for this configured origin; other hosts must be public.
    AllowOrigin(Url),
    /// Allow private and loopback addresses (for local fake-server contract tests).
    AllowPrivate,
}

/// Configuration for one [`HttpHostResolver`] instance.
#[derive(Debug, Clone, Default)]
pub struct HttpHostConfig {
    /// Optional debrid `/unrestrict/link` endpoint (Real-Debrid / AllDebrid / generic).
    pub unrestrict_url: Option<Url>,
    /// Optional `Authorization: Bearer <token>` secret for private HTTP or debrid hosts.
    pub bearer_token: Option<Secret>,
    /// Optional custom HTTP headers sent on same-origin requests.
    pub custom_headers: Vec<(HeaderName, HeaderValue)>,
    /// Optional lowercase hostname allowlist; empty claims all non-`fshare.vn` HTTP(S) hosts.
    pub allowed_hosts: Vec<String>,
    /// SSRF guard policy (`SsrfPolicy::Strict` by default).
    pub ssrf_policy: SsrfPolicy,
}

#[derive(Debug)]
struct UnrestrictHint {
    download_url: Url,
    file_name: Option<String>,
    size_bytes: Option<u64>,
}

#[derive(Debug)]
struct HeadFallback {
    disposition: Option<String>,
    size_bytes: Option<u64>,
}

#[derive(Debug)]
struct ProbeMeta {
    final_url: Url,
    disposition: Option<String>,
    size_bytes: Option<u64>,
    reusable: bool,
}

#[derive(Debug)]
struct ResolvedTarget {
    pin: Option<(String, Vec<SocketAddr>)>,
}

/// Resolves direct HTTP/HTTPS and debrid-unrestricted hosting links for `flasharr-engine`.
pub struct HttpHostResolver {
    id: ProviderId,
    config: HttpHostConfig,
    /// Maps resolved direct CDN URL -> original hosted URL for [`LinkResolver::refresh`].
    origins: Mutex<(HashMap<String, String>, VecDeque<String>)>,
    /// Shared per-host concurrency gate, spacing, and HTTP 429 cooldown.
    throttle: HostThrottle,
}

impl HttpHostResolver {
    /// Zero-config direct HTTP/HTTPS multi-segment DDL resolver with strict SSRF protection.
    pub fn direct_default() -> Self {
        let id = match ProviderId::new(DEFAULT_PROVIDER_ID) {
            Ok(id) => id,
            Err(_) => unreachable!("DEFAULT_PROVIDER_ID is non-empty"),
        };
        Self::new(id, HttpHostConfig::default())
    }

    /// Creates a resolver with explicit provider id and configuration.
    pub fn new(id: ProviderId, mut config: HttpHostConfig) -> Self {
        config.allowed_hosts = config
            .allowed_hosts
            .into_iter()
            .map(|h| h.trim().trim_end_matches('.').to_ascii_lowercase())
            .filter(|h| !h.is_empty())
            .collect();
        Self {
            id,
            config,
            origins: Mutex::new((HashMap::new(), VecDeque::new())),
            throttle: HostThrottle::default(),
        }
    }

    /// Overrides the SSRF policy (for example with a local fake-server origin in tests).
    pub fn with_ssrf_policy(mut self, policy: SsrfPolicy) -> Self {
        self.config.ssrf_policy = policy;
        self
    }

    fn probe_spacing(&self) -> Duration {
        if matches!(self.config.ssrf_policy, SsrfPolicy::AllowPrivate) {
            Duration::ZERO
        } else {
            throttle::DEFAULT_HOST_SPACING
        }
    }

    fn throttle_host(&self, raw_url: &str) -> Option<String> {
        if let Some(endpoint) = &self.config.unrestrict_url {
            return endpoint.host_str().map(str::to_ascii_lowercase);
        }
        Url::parse(raw_url.trim())
            .ok()
            .and_then(|url| url.host_str().map(str::to_ascii_lowercase))
    }

    fn has_credentials(&self) -> bool {
        self.config.bearer_token.is_some() || !self.config.custom_headers.is_empty()
    }

    fn matches_allowed_host(&self, host: &str) -> bool {
        if self.config.allowed_hosts.is_empty() {
            return true;
        }
        let clean = host.trim_end_matches('.').to_ascii_lowercase();
        self.config.allowed_hosts.iter().any(|allowed| {
            clean == *allowed
                || (clean.len() > allowed.len()
                    && clean.ends_with(allowed.as_str())
                    && clean.as_bytes()[clean.len() - allowed.len() - 1] == b'.')
        })
    }

    async fn resolve_url(&self, raw_url: &str) -> Result<DirectLink, CoreError> {
        let parsed = validate_locator_url(raw_url)?;
        if !self.matches_allowed_host(parsed.host_str().unwrap_or_default()) {
            return Err(CoreError::unavailable(format!(
                "{PROVIDER}: host is not in this instance's allowed domains"
            )));
        }
        let (target, hint_name, hint_size, forward_auth) = match &self.config.unrestrict_url {
            Some(endpoint) => {
                let hint = self.unrestrict_link(endpoint, &parsed).await?;
                let same = http::same_origin(endpoint, &hint.download_url);
                (hint.download_url, hint.file_name, hint.size_bytes, same)
            }
            None => (parsed, None, None, true),
        };

        let probe = tokio::time::timeout(
            net_guard::FETCH_TIMEOUT,
            self.probe_checked(&target, forward_auth),
        )
        .await
        .map_err(|_| CoreError::transient(format!("{PROVIDER}: link probe timed out")))??;

        let file_name = probe
            .disposition
            .as_deref()
            .and_then(parse_content_disposition)
            .or_else(|| hint_name.as_deref().and_then(sanitize_filename))
            .unwrap_or_else(|| extract_filename(None, &probe.final_url));
        let final_str = probe.final_url.to_string();
        self.remember(&final_str, raw_url.trim());

        Ok(DirectLink {
            url: SensitiveUrl::new(final_str),
            file_name,
            size_bytes: probe.size_bytes.or(hint_size),
            expires_at: Some(expiry()),
            reusable: probe.reusable,
            checksum: None,
            headers: Vec::new(),
            stream_kind: flasharr_core::ports::DirectLinkKind::File,
        })
    }

    /// Calls a configured debrid `/unrestrict/link` endpoint with Bearer auth.
    async fn unrestrict_link(
        &self,
        endpoint: &Url,
        source_url: &Url,
    ) -> Result<UnrestrictHint, CoreError> {
        let fut = async {
            let target_pin = self.resolve_and_check(endpoint).await?;
            let client = build_pinned_client(&target_pin)?;
            let mut req = client
                .post(endpoint.clone())
                .form(&[("link", source_url.as_str())]);
            req = self.attach_credentials(req);
            let resp = req
                .send()
                .await
                .map_err(|err| http::transport_error(PROVIDER, "debrid unrestrict", &err))?;
            if !resp.status().is_success() {
                return Err(classify_status("debrid unrestrict", &resp));
            }
            let body = read_bounded_bytes(resp, MAX_UNRESTRICT_BODY_BYTES).await?;
            parse_unrestrict_json(&body)
        };
        tokio::time::timeout(net_guard::FETCH_TIMEOUT, fut)
            .await
            .map_err(|_| CoreError::transient(format!("{PROVIDER}: debrid unrestrict timed out")))?
    }

    /// Mirrors `common::net_guard::fetch_checked`'s DNS-pinned hop-by-hop guard
    /// using `HEAD` with `Range: bytes=0-0` `GET` fallback so multi-gigabyte
    /// files are probed safely without buffering the payload.
    async fn probe_checked(
        &self,
        target: &Url,
        forward_auth: bool,
    ) -> Result<ProbeMeta, CoreError> {
        let (head_url, head_auth, head_resp) = self
            .send_guarded(Method::HEAD, target, None, forward_auth)
            .await?;
        let status = head_resp.status();
        if matches!(
            status,
            StatusCode::METHOD_NOT_ALLOWED
                | StatusCode::FORBIDDEN
                | StatusCode::NOT_IMPLEMENTED
                | StatusCode::BAD_REQUEST
        ) {
            return self.probe_range_get(&head_url, head_auth, None).await;
        }
        if !status.is_success() {
            return Err(classify_status("link probe", &head_resp));
        }
        ensure_not_html_headers(head_resp.headers())?;

        let disposition = header_str(head_resp.headers(), header::CONTENT_DISPOSITION);
        let head_len = parse_header_content_length(head_resp.headers());
        let size_bytes = if status == StatusCode::PARTIAL_CONTENT {
            parse_content_range_total(head_resp.headers())
        } else {
            head_len.filter(|&n| n > 0)
        };
        let accept = accept_ranges_support(head_resp.headers());
        if status == StatusCode::PARTIAL_CONTENT || accept == Some(true) {
            return Ok(ProbeMeta {
                final_url: head_url,
                disposition,
                size_bytes,
                reusable: true,
            });
        }
        if accept == Some(false) || head_len == Some(0) {
            return Ok(ProbeMeta {
                final_url: head_url,
                disposition,
                size_bytes: None.or(size_bytes),
                reusable: false,
            });
        }
        let fallback = HeadFallback {
            disposition,
            size_bytes,
        };
        self.probe_range_get(&head_url, head_auth, Some(fallback))
            .await
    }

    async fn probe_range_get(
        &self,
        target: &Url,
        forward_auth: bool,
        fallback: Option<HeadFallback>,
    ) -> Result<ProbeMeta, CoreError> {
        let (final_url, _, mut resp) = self
            .send_guarded(Method::GET, target, Some("bytes=0-0"), forward_auth)
            .await?;
        let status = resp.status();
        if !status.is_success() {
            if let Some(head) = fallback {
                return Ok(ProbeMeta {
                    final_url,
                    disposition: head.disposition,
                    size_bytes: head.size_bytes,
                    reusable: false,
                });
            }
            return Err(classify_status("range probe", &resp));
        }
        ensure_not_html_headers(resp.headers())?;

        let (fb_disp, fb_size) = match fallback {
            Some(h) => (h.disposition, h.size_bytes),
            None => (None, None),
        };
        let disposition = header_str(resp.headers(), header::CONTENT_DISPOSITION).or(fb_disp);
        if status == StatusCode::PARTIAL_CONTENT {
            let size_bytes = parse_content_range_total(resp.headers()).or(fb_size);
            return Ok(ProbeMeta {
                final_url,
                disposition,
                size_bytes,
                reusable: true,
            });
        }
        let reusable = accept_ranges_support(resp.headers()) == Some(true);
        let size_bytes = parse_header_content_length(resp.headers())
            .filter(|&n| n > 0)
            .or(fb_size);
        sniff_non_html_body(&mut resp).await?;
        Ok(ProbeMeta {
            final_url,
            disposition,
            size_bytes,
            reusable,
        })
    }

    async fn send_guarded(
        &self,
        method: Method,
        initial: &Url,
        range: Option<&str>,
        initial_auth: bool,
    ) -> Result<(Url, bool, Response), CoreError> {
        let mut current = initial.clone();
        let mut forward_auth = initial_auth;
        let mut pin = self.resolve_and_check(&current).await?;

        for hop in 0..=net_guard::MAX_REDIRECTS {
            let client = build_pinned_client(&pin)?;
            let mut req = client.request(method.clone(), current.clone());
            if let Some(range_val) = range {
                req = req.header(header::RANGE, range_val);
            }
            if forward_auth {
                req = self.attach_credentials(req);
            }
            let resp = req
                .send()
                .await
                .map_err(|err| http::transport_error(PROVIDER, "link probe", &err))?;
            if !resp.status().is_redirection() {
                return Ok((current, forward_auth, resp));
            }
            if hop == net_guard::MAX_REDIRECTS {
                return Err(CoreError::invalid("redirect rejected: too many hops"));
            }
            let next = next_redirect_target(&current, &resp)?;
            let same = self.validate_redirect(initial, &next, forward_auth)?;
            forward_auth = forward_auth && same;
            if is_fshare_url(&next) {
                return Err(CoreError::invalid(
                    "redirect rejected: target is an fshare.vn URL",
                ));
            }
            pin = self.resolve_and_check(&next).await?;
            current = next;
        }
        Err(CoreError::invalid("redirect rejected: too many hops"))
    }

    fn validate_redirect(
        &self,
        initial: &Url,
        next: &Url,
        carrying_auth: bool,
    ) -> Result<bool, CoreError> {
        if carrying_auth && self.has_credentials() {
            let plan = net_guard::plan_redirect(initial, next.as_str(), true)?;
            return Ok(plan.forward_credentials);
        }
        ensure_clean_http_url(next)?;
        Ok(http::same_origin(initial, next))
    }

    async fn resolve_and_check(&self, url: &Url) -> Result<ResolvedTarget, CoreError> {
        ensure_clean_http_url(url)?;
        let raw_host = url
            .host_str()
            .ok_or_else(|| CoreError::invalid("fetch rejected: no host"))?;
        let unbracketed = raw_host
            .strip_prefix('[')
            .and_then(|inner| inner.strip_suffix(']'))
            .unwrap_or(raw_host);
        let port = url.port_or_known_default().unwrap_or(443);
        let (pin, ips) = if let Ok(ip) = unbracketed.parse::<std::net::IpAddr>() {
            (None, vec![ip])
        } else {
            let addrs = net_guard::resolve(unbracketed, port).await?;
            let ips = addrs.iter().map(SocketAddr::ip).collect();
            (Some((unbracketed.to_owned(), addrs)), ips)
        };
        let explicitly_allowed_origin = (!self.config.allowed_hosts.is_empty()
            && self.matches_allowed_host(unbracketed))
            || self
                .config
                .unrestrict_url
                .as_ref()
                .is_some_and(|origin| http::same_origin(origin, url));
        let check_needed = match &self.config.ssrf_policy {
            SsrfPolicy::Strict => !explicitly_allowed_origin,
            SsrfPolicy::AllowOrigin(origin) => !http::same_origin(origin, url),
            SsrfPolicy::AllowPrivate => false,
        };
        if check_needed {
            net_guard::check_resolved(ips)?;
        }
        Ok(ResolvedTarget { pin })
    }

    fn attach_credentials(&self, mut req: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        if let Some(token) = &self.config.bearer_token {
            let trimmed = token.expose().trim();
            if !trimmed.is_empty() {
                req = req.bearer_auth(trimmed);
            }
        }
        for (name, value) in &self.config.custom_headers {
            req = req.header(name, value);
        }
        req
    }

    fn remember(&self, direct: &str, original: &str) {
        let mut guard = self.origins.lock().unwrap_or_else(PoisonError::into_inner);
        let (map, order) = &mut *guard;
        if map.insert(direct.to_owned(), original.to_owned()).is_none() {
            order.push_back(direct.to_owned());
        }
        while order.len() > REMEMBERED_LINKS {
            if let Some(oldest) = order.pop_front() {
                map.remove(&oldest);
            }
        }
    }

    fn origin_of(&self, direct: &str) -> Option<String> {
        let guard = self.origins.lock().unwrap_or_else(PoisonError::into_inner);
        guard.0.get(direct).cloned()
    }
}

#[async_trait]
impl LinkResolver for HttpHostResolver {
    fn id(&self) -> ProviderId {
        self.id.clone()
    }

    fn handles(&self, locator: &Locator) -> bool {
        let Locator::HostedFile { url } = locator else {
            return false;
        };
        let Ok(parsed) = Url::parse(url.expose().trim()) else {
            return false;
        };
        if !matches!(parsed.scheme(), "http" | "https") {
            return false;
        }
        let Some(host) = parsed.host_str() else {
            return false;
        };
        if host.is_empty() || is_fshare_host(host) {
            return false;
        }
        self.matches_allowed_host(host)
    }

    async fn resolve(&self, locator: &Locator) -> Result<ResolveOutcome, CoreError> {
        let Locator::HostedFile { url } = locator else {
            return Err(CoreError::unavailable(
                "Direct HTTP resolver handles hosted file URLs only",
            ));
        };
        let host = self.throttle_host(url.expose());
        let _permit = match host.as_deref() {
            Some(host) => match self.throttle.acquire(host, self.probe_spacing()).await {
                Ok(permit) => Some(permit),
                Err(retry_after) => return Ok(ResolveOutcome::Pending { retry_after }),
            },
            None => None,
        };
        match self.resolve_url(url.expose()).await {
            Ok(link) => Ok(ResolveOutcome::Ready(vec![link])),
            Err(error) => {
                if let (Some(host), flasharr_core::domain::ErrorClass::RateLimited { retry_after }) =
                    (host.as_deref(), error.class())
                {
                    self.throttle.record_rate_limit(host, *retry_after);
                }
                Err(error)
            }
        }
    }

    async fn refresh(&self, link: &DirectLink) -> Result<DirectLink, CoreError> {
        let source = match self.origin_of(link.url.expose()) {
            Some(origin) => origin,
            None if self.config.unrestrict_url.is_none() => link.url.expose().to_owned(),
            None => {
                return Err(CoreError::unavailable(
                    "Direct HTTP: this debrid link was not resolved here; resolve it again",
                ));
            }
        };
        let host = self.throttle_host(&source);
        let _permit = match host.as_deref() {
            Some(host) => match self.throttle.acquire(host, self.probe_spacing()).await {
                Ok(permit) => Some(permit),
                Err(retry_after) => {
                    return Err(CoreError::rate_limited(
                        retry_after,
                        format!("{PROVIDER}: host is cooling down after HTTP 429"),
                    ));
                }
            },
            None => None,
        };
        let mut fresh = match self.resolve_url(&source).await {
            Ok(fresh) => fresh,
            Err(error) => {
                if let (Some(host), flasharr_core::domain::ErrorClass::RateLimited { retry_after }) =
                    (host.as_deref(), error.class())
                {
                    self.throttle.record_rate_limit(host, *retry_after);
                }
                return Err(error);
            }
        };
        fresh.file_name.clone_from(&link.file_name);
        Ok(fresh)
    }

    async fn release(&self, _locator: &Locator) -> Result<(), CoreError> {
        Ok(())
    }
}

/// True when `host` is `fshare.vn` or any subdomain of `fshare.vn`.
pub fn is_fshare_host(host: &str) -> bool {
    let clean = host.trim_end_matches('.').to_ascii_lowercase();
    clean == "fshare.vn" || clean.ends_with(".fshare.vn")
}

fn is_fshare_url(url: &Url) -> bool {
    url.host_str().is_some_and(is_fshare_host)
}

fn validate_locator_url(raw: &str) -> Result<Url, CoreError> {
    let url = Url::parse(raw.trim())
        .map_err(|_| CoreError::invalid(format!("{PROVIDER}: invalid URL")))?;
    ensure_clean_http_url(&url)?;
    if is_fshare_url(&url) {
        return Err(CoreError::unavailable(
            "Direct HTTP resolver yields fshare.vn links to Fshare",
        ));
    }
    Ok(url)
}

fn ensure_clean_http_url(url: &Url) -> Result<(), CoreError> {
    if !matches!(url.scheme(), "http" | "https") {
        return Err(CoreError::invalid(
            "fetch rejected: scheme is not http or https",
        ));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(CoreError::invalid(
            "fetch rejected: URL carries embedded user credentials",
        ));
    }
    if url.host_str().is_none_or(str::is_empty) {
        return Err(CoreError::invalid("fetch rejected: URL has no host"));
    }
    Ok(())
}

fn build_pinned_client(target: &ResolvedTarget) -> Result<reqwest::Client, CoreError> {
    let mut builder = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(CONNECT_TIMEOUT)
        .timeout(net_guard::FETCH_TIMEOUT)
        .user_agent(USER_AGENT);
    if let Some((host, addrs)) = &target.pin {
        builder = builder.resolve_to_addrs(host, addrs);
    }
    builder
        .build()
        .map_err(|_| CoreError::permanent("cannot build the direct HTTP probe client"))
}

fn next_redirect_target(current: &Url, resp: &Response) -> Result<Url, CoreError> {
    let location = resp
        .headers()
        .get(header::LOCATION)
        .and_then(|v| v.to_str().ok())
        .ok_or_else(|| CoreError::invalid("redirect rejected: missing Location header"))?;
    current
        .join(location)
        .map_err(|_| CoreError::invalid("redirect rejected: malformed Location header"))
}

fn ensure_not_html_headers(headers: &HeaderMap) -> Result<(), CoreError> {
    if let Some(raw) = headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
    {
        let mime = raw
            .split(';')
            .next()
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase();
        if matches!(mime.as_str(), "text/html" | "application/xhtml+xml") {
            return Err(CoreError::invalid(
                "Direct HTTP: link returned an HTML webpage instead of a downloadable file",
            ));
        }
    }
    Ok(())
}

async fn sniff_non_html_body(resp: &mut Response) -> Result<(), CoreError> {
    let mut sample = Vec::with_capacity(HTML_SNIFF_BYTES);
    while sample.len() < HTML_SNIFF_BYTES {
        let Some(chunk) = resp
            .chunk()
            .await
            .map_err(|_| CoreError::unavailable("Direct HTTP: probe body could not be read"))?
        else {
            break;
        };
        let take = (HTML_SNIFF_BYTES - sample.len()).min(chunk.len());
        sample.extend_from_slice(&chunk[..take]);
        if chunk.len() >= take {
            break;
        }
    }
    let trimmed = sample.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&sample);
    let start = trimmed
        .iter()
        .position(|b| !b.is_ascii_whitespace())
        .unwrap_or(trimmed.len());
    let lower: Vec<u8> = trimmed[start..]
        .iter()
        .take(16)
        .map(u8::to_ascii_lowercase)
        .collect();
    if lower.starts_with(b"<!doctype html") || lower.starts_with(b"<html") {
        return Err(CoreError::invalid(
            "Direct HTTP: link body is an HTML webpage instead of a downloadable file",
        ));
    }
    Ok(())
}

fn accept_ranges_support(headers: &HeaderMap) -> Option<bool> {
    let raw = headers.get(header::ACCEPT_RANGES)?.to_str().ok()?;
    let lower = raw.trim().to_ascii_lowercase();
    if lower.split(',').any(|tok| tok.trim() == "bytes") {
        Some(true)
    } else if lower == "none" {
        Some(false)
    } else {
        None
    }
}

fn parse_header_content_length(headers: &HeaderMap) -> Option<u64> {
    headers
        .get(header::CONTENT_LENGTH)?
        .to_str()
        .ok()?
        .trim()
        .parse::<u64>()
        .ok()
}

/// Parses total file size from `Content-Range: bytes <start>-<end>/<total>`.
pub fn parse_content_range_total(headers: &HeaderMap) -> Option<u64> {
    let raw = headers.get(header::CONTENT_RANGE)?.to_str().ok()?.trim();
    let rest = raw
        .get(..5)
        .filter(|prefix| prefix.eq_ignore_ascii_case("bytes"))
        .and_then(|_| raw.get(5..))?
        .trim();
    let (range_part, total_part) = rest.split_once('/')?;
    let range_trimmed = range_part.trim();
    if range_trimmed != "*" {
        let (start_s, end_s) = range_trimmed.split_once('-')?;
        let start = start_s.trim().parse::<u64>().ok()?;
        let end = end_s.trim().parse::<u64>().ok()?;
        if start > end {
            return None;
        }
    }
    let total_trimmed = total_part.trim();
    if total_trimmed == "*" {
        return None;
    }
    total_trimmed.parse::<u64>().ok().filter(|&n| n > 0)
}

fn header_str(headers: &HeaderMap, name: HeaderName) -> Option<String> {
    headers
        .get(name)
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned)
}

fn classify_status(action: &str, resp: &Response) -> CoreError {
    let status = resp.status();
    let message = format!("{PROVIDER}: {action} answered HTTP {}", status.as_u16());
    match status {
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => CoreError::auth(message),
        StatusCode::NOT_FOUND | StatusCode::GONE => CoreError::not_found(message),
        StatusCode::TOO_MANY_REQUESTS => {
            let delay = resp
                .headers()
                .get(header::RETRY_AFTER)
                .and_then(|v| v.to_str().ok())
                .and_then(|s| s.trim().parse::<u64>().ok())
                .map_or(DEFAULT_RETRY_AFTER, Duration::from_secs);
            CoreError::rate_limited(delay, message)
        }
        s if s.is_server_error() => CoreError::transient(message),
        _ => CoreError::unavailable(message),
    }
}

async fn read_bounded_bytes(mut resp: Response, max_bytes: usize) -> Result<Vec<u8>, CoreError> {
    let mut out = Vec::new();
    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|_| CoreError::unavailable("Direct HTTP: could not read API response"))?
    {
        if out.len().saturating_add(chunk.len()) > max_bytes {
            return Err(CoreError::invalid(
                "Direct HTTP: unrestrict response body is too large",
            ));
        }
        out.extend_from_slice(&chunk);
    }
    Ok(out)
}

/// Parses Real-Debrid, AllDebrid, or generic `/unrestrict/link` JSON responses.
fn parse_unrestrict_json(bytes: &[u8]) -> Result<UnrestrictHint, CoreError> {
    let value: serde_json::Value = serde_json::from_slice(bytes).map_err(|_| {
        CoreError::unavailable("Direct HTTP: unrestrict endpoint sent invalid JSON")
    })?;
    if value.get("status").and_then(serde_json::Value::as_str) == Some("error") {
        let code = value
            .pointer("/error/code")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("ERROR");
        if code.contains("AUTH") || code.contains("TOKEN") {
            return Err(CoreError::auth(format!(
                "{PROVIDER}: debrid unrestrict rejected credentials ({code})"
            )));
        }
        return Err(CoreError::unavailable(format!(
            "{PROVIDER}: debrid unrestrict failed ({code})"
        )));
    }
    if let Some(err_msg) = value.get("error").and_then(serde_json::Value::as_str) {
        return Err(CoreError::unavailable(format!(
            "{PROVIDER}: debrid unrestrict failed ({err_msg})"
        )));
    }
    let scope = value.get("data").unwrap_or(&value);
    let url_str = [
        "download",
        "download_url",
        "direct_url",
        "unrestricted_url",
        "link",
        "url",
    ]
    .into_iter()
    .find_map(|key| scope.get(key).and_then(serde_json::Value::as_str))
    .ok_or_else(|| {
        CoreError::unavailable("Direct HTTP: unrestrict response contained no download URL")
    })?;
    let download_url = Url::parse(url_str.trim())
        .map_err(|_| CoreError::unavailable("Direct HTTP: unrestrict response URL is invalid"))?;
    ensure_clean_http_url(&download_url)?;
    let file_name = ["filename", "name"]
        .into_iter()
        .find_map(|k| scope.get(k).and_then(serde_json::Value::as_str))
        .map(str::to_owned);
    let size_bytes = ["filesize", "size", "size_bytes"]
        .into_iter()
        .find_map(|k| scope.get(k).and_then(serde_json::Value::as_u64))
        .filter(|&n| n > 0);
    Ok(UnrestrictHint {
        download_url,
        file_name,
        size_bytes,
    })
}

/// Parses custom headers from either a JSON object or newline-separated `Header: Value` lines.
pub fn parse_custom_headers(raw: &str) -> Result<Vec<(HeaderName, HeaderValue)>, CoreError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    if trimmed.starts_with('{') {
        let map: serde_json::Map<String, serde_json::Value> = serde_json::from_str(trimmed)
            .map_err(|_| CoreError::invalid("Custom headers JSON must be an object."))?;
        let mut headers = Vec::with_capacity(map.len());
        for (k, v) in map {
            let val_str = v
                .as_str()
                .ok_or_else(|| CoreError::invalid("Custom header values must be strings."))?;
            headers.push(parse_one_header(&k, val_str)?);
        }
        return Ok(headers);
    }
    let mut headers = Vec::new();
    for line in trimmed.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((name, val)) = line.split_once(':') else {
            return Err(CoreError::invalid(
                "Each custom header line must have the form 'Header-Name: value'.",
            ));
        };
        headers.push(parse_one_header(name, val)?);
    }
    Ok(headers)
}

fn parse_one_header(raw_name: &str, raw_val: &str) -> Result<(HeaderName, HeaderValue), CoreError> {
    let name = HeaderName::from_bytes(raw_name.trim().as_bytes()).map_err(|_| {
        CoreError::invalid(format!("Invalid custom header name '{}'.", raw_name.trim()))
    })?;
    if matches!(
        name.as_str(),
        "host" | "range" | "content-length" | "transfer-encoding"
    ) {
        return Err(CoreError::invalid(format!(
            "Custom header '{}' cannot override transport framing.",
            name.as_str()
        )));
    }
    let value = HeaderValue::from_str(raw_val.trim()).map_err(|_| {
        CoreError::invalid(format!("Invalid value for header '{}'.", name.as_str()))
    })?;
    Ok((name, value))
}

fn expiry() -> Timestamp {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| {
            i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX)
        });
    let lifetime = i64::try_from(LINK_LIFETIME.as_millis()).unwrap_or(i64::MAX);
    Timestamp(now).plus_millis(lifetime)
}

#[cfg(test)]
mod tests {
    use std::sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    };

    use axum::{
        extract::Form,
        http::{header, HeaderMap, StatusCode},
        response::IntoResponse,
        routing::{get, post},
        Json, Router,
    };
    use flasharr_core::domain::{
        info_hash::InfoHash, locator::TorrentSource, ErrorClass, Locator, ProviderId, SensitiveUrl,
    };

    use super::*;

    fn file_locator(url: &str) -> Locator {
        Locator::HostedFile {
            url: SensitiveUrl::new(url),
        }
    }

    async fn spawn_fake_server(app: Router) -> Url {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });
        Url::parse(&format!("http://{addr}")).unwrap()
    }

    #[test]
    fn handles_claims_non_fshare_http_files_and_declines_fshare_or_other_schemes() {
        let resolver = HttpHostResolver::direct_default();

        // Direct HTTP/HTTPS and non-fshare hosts are claimed.
        assert!(resolver.handles(&file_locator(
            "https://cdn.example.com/Movie.2026.1080p.mkv"
        )));
        assert!(resolver.handles(&file_locator("http://dl.debrid.example/d/TOKEN/video.mp4")));
        assert!(resolver.handles(&file_locator("https://notfshare.vn/file/ABC123.mkv")));
        assert!(resolver.handles(&file_locator("https://cdn.example.com/fshare.vn.mkv")));

        // fshare.vn and all *.fshare.vn subdomains are explicitly yielded to FshareResolver.
        assert!(!resolver.handles(&file_locator("https://www.fshare.vn/file/ABC123")));
        assert!(!resolver.handles(&file_locator("https://fshare.vn/file/ABC123")));
        assert!(!resolver.handles(&file_locator("http://download01.fshare.vn/file/ABC123")));
        assert!(!resolver.handles(&file_locator("HTTPS://WWW.FSHARE.VN/file/ABC123")));

        // Non-HTTP schemes and non-HostedFile locators are declined.
        assert!(!resolver.handles(&file_locator(
            "magnet:?xt=urn:btih:abcdef0123456789abcdef0123456789abcdef01"
        )));
        assert!(!resolver.handles(&file_locator("prowlarr://indexer/123")));
        assert!(!resolver.handles(&file_locator("prowlarr-ref://ref-123")));
        assert!(!resolver.handles(&file_locator("ftp://files.example.com/movie.mkv")));
        assert!(!resolver.handles(&Locator::HostedFolder {
            url: SensitiveUrl::new("https://cdn.example.com/folder/1"),
        }));
        assert!(!resolver.handles(&Locator::Torrent {
            info_hash: Some(InfoHash::parse("abcdef0123456789abcdef0123456789abcdef01").unwrap()),
            source: TorrentSource::Magnet {
                uri: SensitiveUrl::new(
                    "magnet:?xt=urn:btih:abcdef0123456789abcdef0123456789abcdef01"
                ),
            },
        }));
    }

    #[tokio::test]
    async fn resolves_range_capable_206_direct_http_host_as_reusable_for_multisegment() {
        let total_size: u64 = 4_294_967_296; // 4 GiB MKV
        let app = Router::new().route(
            "/downloads/stream",
            get(move |headers: HeaderMap| async move {
                if headers.get(header::RANGE).and_then(|v| v.to_str().ok()) == Some("bytes=0-0") {
                    (
                        StatusCode::PARTIAL_CONTENT,
                        [
                            (header::CONTENT_TYPE, "video/x-matroska".to_owned()),
                            (
                                header::CONTENT_RANGE,
                                format!("bytes 0-0/{total_size}"),
                            ),
                            (header::CONTENT_LENGTH, "1".to_owned()),
                            (
                                header::CONTENT_DISPOSITION,
                                "attachment; filename=\"Phim.2026.mkv\"; filename*=UTF-8''%C4%90%E1%BA%A5t%20R%E1%BB%ABng%20Ph%C6%B0%C6%A1ng%20Nam%20%282023%29.mkv".to_owned(),
                            ),
                        ],
                        vec![0x1Au8],
                    )
                        .into_response()
                } else {
                    (
                        StatusCode::OK,
                        [
                            (header::CONTENT_TYPE, "video/x-matroska".to_owned()),
                            (header::CONTENT_LENGTH, total_size.to_string()),
                        ],
                        Vec::<u8>::new(),
                    )
                        .into_response()
                }
            }),
        );
        let origin = spawn_fake_server(app).await;
        let resolver = HttpHostResolver::direct_default()
            .with_ssrf_policy(SsrfPolicy::AllowOrigin(origin.clone()));

        let target = format!("{origin}downloads/stream");
        let outcome = resolver.resolve(&file_locator(&target)).await.unwrap();
        let ResolveOutcome::Ready(links) = outcome else {
            panic!("expected Ready links");
        };
        assert_eq!(links.len(), 1);
        let link = &links[0];
        assert_eq!(link.url.expose(), target);
        assert_eq!(link.file_name, "Đất Rừng Phương Nam (2023).mkv");
        assert_eq!(link.size_bytes, Some(total_size));
        assert!(link.reusable, "206 Partial Content must set reusable: true");
    }

    #[tokio::test]
    async fn head_405_and_403_fall_back_to_range_bytes_0_0_get() {
        let head_hits = Arc::new(AtomicUsize::new(0));
        let get_hits = Arc::new(AtomicUsize::new(0));
        let h1 = Arc::clone(&head_hits);
        let g1 = Arc::clone(&get_hits);

        let app = Router::new().route(
            "/s3-presigned/Mai%20%282024%29%20Vietsub.mkv",
            axum::routing::head(move || {
                let h1 = Arc::clone(&h1);
                async move {
                    let n = h1.fetch_add(1, Ordering::SeqCst);
                    if n == 0 {
                        StatusCode::METHOD_NOT_ALLOWED
                    } else {
                        StatusCode::FORBIDDEN
                    }
                }
            })
            .get(move |headers: HeaderMap| {
                let g1 = Arc::clone(&g1);
                async move {
                    g1.fetch_add(1, Ordering::SeqCst);
                    assert_eq!(
                        headers.get(header::RANGE).and_then(|v| v.to_str().ok()),
                        Some("bytes=0-0")
                    );
                    (
                        StatusCode::PARTIAL_CONTENT,
                        [
                            (header::CONTENT_TYPE, "application/octet-stream"),
                            (header::CONTENT_RANGE, "bytes 0-0/8589934592"),
                            (header::CONTENT_LENGTH, "1"),
                        ],
                        vec![0x1Au8],
                    )
                }
            }),
        );
        let origin = spawn_fake_server(app).await;
        let resolver = HttpHostResolver::direct_default()
            .with_ssrf_policy(SsrfPolicy::AllowOrigin(origin.clone()));
        let url =
            format!("{origin}s3-presigned/Mai%20%282024%29%20Vietsub.mkv?X-Amz-Signature=abc");

        // First call tests HEAD -> 405 Method Not Allowed fallback.
        let ResolveOutcome::Ready(links_405) = resolver.resolve(&file_locator(&url)).await.unwrap()
        else {
            panic!("expected Ready");
        };
        assert!(links_405[0].reusable);
        assert_eq!(links_405[0].size_bytes, Some(8_589_934_592));
        assert_eq!(links_405[0].file_name, "Mai (2024) Vietsub.mkv");

        // Second call (via refresh) tests HEAD -> 403 Forbidden fallback on GET-only signed URLs.
        let refreshed = resolver.refresh(&links_405[0]).await.unwrap();
        assert!(refreshed.reusable);
        assert_eq!(refreshed.size_bytes, Some(8_589_934_592));
        assert_eq!(refreshed.file_name, "Mai (2024) Vietsub.mkv");
        assert_eq!(head_hits.load(Ordering::SeqCst), 2);
        assert_eq!(get_hits.load(Ordering::SeqCst), 2);
    }

    #[tokio::test]
    async fn non_range_200_server_sets_reusable_false_for_single_stream_fallback() {
        let app = Router::new().route(
            "/legacy/archive.mkv",
            get(|| async {
                let mut payload = vec![0u8; 65_536];
                payload[..4].copy_from_slice(&[0x1A, 0x45, 0xDF, 0xA3]);
                (
                    StatusCode::OK,
                    [(header::CONTENT_TYPE, "video/x-matroska")],
                    payload,
                )
            }),
        );
        let origin = spawn_fake_server(app).await;
        let resolver = HttpHostResolver::direct_default()
            .with_ssrf_policy(SsrfPolicy::AllowOrigin(origin.clone()));

        let ResolveOutcome::Ready(links) = resolver
            .resolve(&file_locator(&format!("{origin}legacy/archive.mkv")))
            .await
            .unwrap()
        else {
            panic!("expected Ready");
        };
        assert!(
            !links[0].reusable,
            "server ignoring Range must set reusable: false"
        );
        assert_eq!(links[0].size_bytes, Some(65_536));
        assert_eq!(links[0].file_name, "archive.mkv");
    }

    #[tokio::test]
    async fn rejects_text_html_login_wall_and_disguised_html_body_with_invalid_class() {
        let app = Router::new()
            .route(
                "/files/Movie.2026.1080p.mkv",
                get(|| async {
                    (
                        StatusCode::OK,
                        [(header::CONTENT_TYPE, "text/html; charset=utf-8")],
                        "<!DOCTYPE html><html><body>Login required</body></html>",
                    )
                }),
            )
            .route(
                "/files/Disguised.2026.mkv",
                axum::routing::head(|| async { StatusCode::METHOD_NOT_ALLOWED }).get(|| async {
                    (
                        StatusCode::OK,
                        [(header::CONTENT_TYPE, "application/octet-stream")],
                        "  <!DOCTYPE html><html><body>Expired link</body></html>",
                    )
                }),
            );
        let origin = spawn_fake_server(app).await;
        let resolver = HttpHostResolver::direct_default()
            .with_ssrf_policy(SsrfPolicy::AllowOrigin(origin.clone()));

        let err1 = resolver
            .resolve(&file_locator(&format!(
                "{origin}files/Movie.2026.1080p.mkv"
            )))
            .await
            .unwrap_err();
        assert_eq!(err1.class(), &ErrorClass::Invalid);
        assert!(err1.message().contains("HTML"));

        let err2 = resolver
            .resolve(&file_locator(&format!("{origin}files/Disguised.2026.mkv")))
            .await
            .unwrap_err();
        assert_eq!(err2.class(), &ErrorClass::Invalid);
    }

    #[tokio::test]
    async fn blocks_ssrf_loopback_and_private_ips_when_policy_is_strict() {
        let app = Router::new().route(
            "/secret.mkv",
            get(|| async {
                (
                    StatusCode::OK,
                    [
                        (header::CONTENT_TYPE, "video/x-matroska"),
                        (header::ACCEPT_RANGES, "bytes"),
                        (header::CONTENT_LENGTH, "1024"),
                    ],
                    vec![0x1A, 0x45, 0xDF, 0xA3],
                )
            }),
        );
        let loopback_origin = spawn_fake_server(app).await;

        // Default strict SSRF policy MUST reject loopback before any socket connects.
        let strict_resolver = HttpHostResolver::direct_default();
        for blocked in [
            format!("{loopback_origin}secret.mkv"),
            "http://127.0.0.1:9/secret.mkv".to_owned(),
            "http://[::1]:9/secret.mkv".to_owned(),
            "http://10.0.0.1/secret.mkv".to_owned(),
            "http://192.168.1.1/secret.mkv".to_owned(),
        ] {
            let err = strict_resolver
                .resolve(&file_locator(&blocked))
                .await
                .unwrap_err();
            assert_eq!(err.class(), &ErrorClass::Invalid, "must block {blocked}");
            assert!(
                err.message().contains("private address"),
                "unexpected error for {blocked}: {}",
                err.message()
            );
        }

        // An admin-configured http_host instance explicitly listing 127.0.0.1 in
        // allowed_hosts permits that host (rule S3) while still rejecting other private IPs.
        let admin_resolver = HttpHostResolver::new(
            ProviderId::new("lan-nas").unwrap(),
            HttpHostConfig {
                allowed_hosts: vec!["127.0.0.1".to_owned()],
                ssrf_policy: SsrfPolicy::Strict,
                ..HttpHostConfig::default()
            },
        );
        let ResolveOutcome::Ready(links) = admin_resolver
            .resolve(&file_locator(&format!("{loopback_origin}secret.mkv")))
            .await
            .unwrap()
        else {
            panic!("expected Ready for admin-allowed loopback host");
        };
        assert_eq!(links[0].size_bytes, Some(1024));
        assert!(!admin_resolver.handles(&file_locator("http://10.0.0.1/secret.mkv")));
    }

    #[tokio::test]
    async fn supports_debrid_unrestrict_api_with_bearer_token_and_refresh() {
        let state = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&state);

        let app = Router::new()
            .route(
                "/rest/1.0/unrestrict/link",
                post(
                    move |headers: HeaderMap, Form(form): Form<HashMap<String, String>>| {
                        let counter = Arc::clone(&counter);
                        async move {
                            let auth = headers
                                .get(header::AUTHORIZATION)
                                .and_then(|v| v.to_str().ok())
                                .unwrap_or_default();
                            if auth != "Bearer DEBRID_TEST_TOKEN" {
                                return (
                                    StatusCode::UNAUTHORIZED,
                                    Json(serde_json::json!({"error": "bad_token"})),
                                )
                                    .into_response();
                            }
                            let n = counter.fetch_add(1, Ordering::SeqCst);
                            let submitted_link = form.get("link").cloned().unwrap_or_default();
                            assert!(submitted_link.contains("rapidhost.example"));
                            // Determine current host dynamically from X-Test-Origin header.
                            let base = headers
                                .get("x-test-origin")
                                .and_then(|v| v.to_str().ok())
                                .unwrap_or_default();
                            (
                                StatusCode::OK,
                                Json(serde_json::json!({
                                    "filename": "Lật Mặt 7 (2024) 2160p.mkv",
                                    "filesize": 12_884_901_888u64,
                                    "download": format!("{base}cdn/dl-{n}.mkv"),
                                })),
                            )
                                .into_response()
                        }
                    },
                ),
            )
            .route(
                "/cdn/:file",
                axum::routing::head(|| async {
                    (
                        StatusCode::OK,
                        [
                            (header::CONTENT_TYPE, "video/x-matroska"),
                            (header::ACCEPT_RANGES, "bytes"),
                            (header::CONTENT_LENGTH, "12884901888"),
                        ],
                    )
                }),
            );
        let origin = spawn_fake_server(app).await;

        let config = HttpHostConfig {
            unrestrict_url: Some(origin.join("/rest/1.0/unrestrict/link").unwrap()),
            bearer_token: Some(Secret::new("DEBRID_TEST_TOKEN")),
            custom_headers: parse_custom_headers(&format!("X-Test-Origin: {origin}")).unwrap(),
            allowed_hosts: Vec::new(),
            ssrf_policy: SsrfPolicy::AllowOrigin(origin.clone()),
        };
        let resolver = HttpHostResolver::new(ProviderId::new("debrid-1").unwrap(), config);

        let locked = file_locator("https://rapidhost.example/file/XYZ999");
        let ResolveOutcome::Ready(links) = resolver.resolve(&locked).await.unwrap() else {
            panic!("expected Ready");
        };
        assert_eq!(links[0].url.expose(), format!("{origin}cdn/dl-0.mkv"));
        assert_eq!(links[0].file_name, "Lật Mặt 7 (2024) 2160p.mkv");
        assert_eq!(links[0].size_bytes, Some(12_884_901_888));
        assert!(links[0].reusable);

        // Refresh re-unrestricts the original hosted link to obtain a fresh CDN token.
        let refreshed = resolver.refresh(&links[0]).await.unwrap();
        assert_eq!(refreshed.url.expose(), format!("{origin}cdn/dl-1.mkv"));
        assert_eq!(refreshed.file_name, "Lật Mặt 7 (2024) 2160p.mkv");
        assert_eq!(resolver.release(&locked).await, Ok(()));
    }

    #[tokio::test]
    async fn follows_same_origin_redirects_and_handles_alldebrid_json_and_auth_errors() {
        let app = Router::new()
            .route(
                "/short/movie",
                get(|| async {
                    (
                        StatusCode::FOUND,
                        [(header::LOCATION, "/storage/Phim%20Hay%202026.mkv")],
                    )
                }),
            )
            .route(
                "/storage/Phim%20Hay%202026.mkv",
                axum::routing::head(|| async {
                    (
                        StatusCode::OK,
                        [
                            (header::CONTENT_TYPE, "video/x-matroska"),
                            (header::ACCEPT_RANGES, "bytes"),
                            (header::CONTENT_LENGTH, "734003200"),
                        ],
                    )
                }),
            )
            .route(
                "/v4/link/unlock",
                post(|headers: HeaderMap| async move {
                    let ok = headers
                        .get(header::AUTHORIZATION)
                        .and_then(|v| v.to_str().ok())
                        == Some("Bearer GOOD_KEY");
                    if !ok {
                        return Json(serde_json::json!({
                            "status": "error",
                            "error": { "code": "AUTH_BAD_APIKEY", "message": "Invalid key" }
                        }));
                    }
                    let base = headers
                        .get("x-origin")
                        .and_then(|v| v.to_str().ok())
                        .unwrap_or_default();
                    Json(serde_json::json!({
                        "status": "success",
                        "data": {
                            "link": format!("{base}short/movie"),
                            "filename": "AllDebrid.Movie.2026.mkv",
                            "filesize": 734_003_200u64
                        }
                    }))
                }),
            );
        let origin = spawn_fake_server(app).await;

        let bad_cfg = HttpHostConfig {
            unrestrict_url: Some(origin.join("/v4/link/unlock").unwrap()),
            bearer_token: Some(Secret::new("WRONG_KEY")),
            custom_headers: parse_custom_headers(&format!(r#"{{"X-Origin": "{origin}"}}"#))
                .unwrap(),
            allowed_hosts: Vec::new(),
            ssrf_policy: SsrfPolicy::AllowOrigin(origin.clone()),
        };
        let bad_resolver = HttpHostResolver::new(ProviderId::new("ad-bad").unwrap(), bad_cfg);
        let auth_err = bad_resolver
            .resolve(&file_locator("https://hoster.example/dl/1"))
            .await
            .unwrap_err();
        assert_eq!(auth_err.class(), &ErrorClass::Auth);

        let good_cfg = HttpHostConfig {
            unrestrict_url: Some(origin.join("/v4/link/unlock").unwrap()),
            bearer_token: Some(Secret::new("GOOD_KEY")),
            custom_headers: parse_custom_headers(&format!(r#"{{"X-Origin": "{origin}"}}"#))
                .unwrap(),
            allowed_hosts: Vec::new(),
            ssrf_policy: SsrfPolicy::AllowOrigin(origin.clone()),
        };
        let good_resolver = HttpHostResolver::new(ProviderId::new("ad-ok").unwrap(), good_cfg);
        let ResolveOutcome::Ready(links) = good_resolver
            .resolve(&file_locator("https://hoster.example/dl/1"))
            .await
            .unwrap()
        else {
            panic!("expected Ready");
        };
        assert_eq!(
            links[0].url.expose(),
            format!("{origin}storage/Phim%20Hay%202026.mkv")
        );
        assert_eq!(links[0].file_name, "AllDebrid.Movie.2026.mkv");
        assert_eq!(links[0].size_bytes, Some(734_003_200));
        assert!(links[0].reusable);
    }

    #[tokio::test]
    async fn resolve_returns_pending_without_hitting_server_during_429_cooldown() {
        use std::sync::{
            atomic::{AtomicUsize, Ordering},
            Arc,
        };

        let hits = Arc::new(AtomicUsize::new(0));
        let hits_bg = Arc::clone(&hits);
        let app = axum::Router::new().route(
            "/resolve/torbox/item",
            axum::routing::any(move || {
                let hits = Arc::clone(&hits_bg);
                async move {
                    hits.fetch_add(1, Ordering::SeqCst);
                    (
                        axum::http::StatusCode::TOO_MANY_REQUESTS,
                        [(axum::http::header::RETRY_AFTER, "30")],
                        "",
                    )
                }
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let resolver = HttpHostResolver::direct_default().with_ssrf_policy(SsrfPolicy::AllowPrivate);
        let loc = file_locator(&format!("http://{addr}/resolve/torbox/item"));

        let first = resolver.resolve(&loc).await.unwrap_err();
        assert!(matches!(
            first.class(),
            flasharr_core::domain::ErrorClass::RateLimited { .. }
        ));
        assert_eq!(hits.load(Ordering::SeqCst), 1);

        let second = resolver.resolve(&loc).await.unwrap();
        match second {
            ResolveOutcome::Pending { retry_after } => {
                assert!(retry_after > Duration::from_secs(20) && retry_after <= Duration::from_secs(30));
            }
            other => panic!("expected Pending during cooldown, got {other:?}"),
        }
        assert_eq!(hits.load(Ordering::SeqCst), 1);

        server.abort();
    }
}
