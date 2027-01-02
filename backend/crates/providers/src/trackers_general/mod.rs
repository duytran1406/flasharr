//! Built-in zero-Prowlarr public torrent tracker plugins (`YTS`, `EZTV`, `1337x`).
//!
//! All adapters share [`TrackerClient`] and [`RatePacer`], enforcing:
//! - Configurable mirror `base_url` with zero-config defaults.
//! - Polite request pacing (`>= 1500 ms` between requests per tracker instance).
//! - SSRF-checked, DNS-pinned, size-bounded HTTP fetches via
//!   [`crate::common::net_guard::fetch_checked`] and profile validation via
//!   [`crate::common::http::build_client`].

pub mod descriptors;
pub mod eztv;
pub mod x1337;
pub mod yts;

pub use descriptors::{descriptors, eztv_descriptor, x1337_descriptor, yts_descriptor};

use std::{
    fmt::Write as _,
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use flasharr_core::{
    domain::{CoreError, ErrorClass, InfoHash},
    ports::SearchQuery,
};
use reqwest::Url;

use crate::common::{
    http::{
        build_client_with_options, same_origin, ClientBuildOptions, EgressRoute, HttpProfile,
        RedirectRule, TransportMode,
    },
    net_guard::{fetch_checked, FetchPolicy},
};

/// Minimum polite delay between requests to any public tracker (`1500 ms`).
pub const MIN_PACE_MS: u64 = 1_500;

/// Minimum polite [`Duration`] between requests (`1500 ms`).
pub const MIN_REQUEST_INTERVAL: Duration = Duration::from_millis(MIN_PACE_MS);

/// Maximum UTF-8 response body size accepted from a public tracker (`4 MiB`).
pub const MAX_RESPONSE_BYTES: u64 = 4 * 1024 * 1024;

const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const USER_AGENT: &str = concat!("Flasharr/", env!("CARGO_PKG_VERSION"));
const DEFAULT_RETRY_AFTER: Duration = Duration::from_secs(60);

/// Well-known public BitTorrent trackers appended to hash-constructed magnets.
pub const PUBLIC_TRACKERS: &[&str] = &[
    "udp://open.demonii.com:1337/announce",
    "udp://tracker.openbittorrent.com:80",
    "udp://tracker.coppersurfer.tk:6969",
    "udp://glotorrents.pw:6969/announce",
    "udp://tracker.opentrackr.org:1337/announce",
    "udp://torrent.gresille.org:80/announce",
    "udp://p4p.arenabg.com:1337",
    "udp://tracker.leechers-paradise.org:6969",
];

/// Slot-reserving polite rate pacer enforcing `>= 1500 ms` spacing across
/// sequential and concurrent requests without holding a lock across `.await`.
#[derive(Clone)]
pub struct RatePacer {
    interval: Duration,
    next_slot: Arc<Mutex<Option<tokio::time::Instant>>>,
}

impl RatePacer {
    /// Creates a pacer, clamping `interval` to at least [`MIN_REQUEST_INTERVAL`].
    pub fn new(interval: Duration) -> Self {
        Self {
            interval: interval.max(MIN_REQUEST_INTERVAL),
            next_slot: Arc::new(Mutex::new(None)),
        }
    }

    /// The enforced minimum interval between requests.
    pub fn interval(&self) -> Duration {
        self.interval
    }

    /// Reserves the next polite request slot and sleeps until it arrives.
    pub async fn wait(&self) {
        let sleep_until = {
            let mut guard = self
                .next_slot
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            let now = tokio::time::Instant::now();
            match *guard {
                Some(next) if next > now => {
                    *guard = Some(next + self.interval);
                    Some(next)
                }
                _ => {
                    *guard = Some(now + self.interval);
                    None
                }
            }
        };
        if let Some(deadline) = sleep_until {
            tokio::time::sleep_until(deadline).await;
        }
    }
}

/// Shared HTTP transport for a public tracker mirror.
#[derive(Clone)]
pub struct TrackerClient {
    provider: &'static str,
    base_url: Url,
    pacer: RatePacer,
    allow_configured_private: bool,
    _client: reqwest::Client,
}

impl TrackerClient {
    /// Validates `base_url` and builds the client without performing network I/O.
    pub fn new(
        provider: &'static str,
        base_url: &str,
        min_interval: Duration,
    ) -> Result<Self, CoreError> {
        let normalized = normalize_base_url(base_url, provider)?;
        let profile = HttpProfile {
            name: provider,
            timeout: REQUEST_TIMEOUT,
            connect_timeout: CONNECT_TIMEOUT,
            user_agent: USER_AGENT,
            redirects: RedirectRule::SameOriginOnly,
        };
        let client = build_client_with_options(
            &profile,
            &ClientBuildOptions {
                transport: TransportMode::ApiH2,
                egress: EgressRoute::EnvVpnProxy,
                dns_guard: None,
            },
        )?;
        Ok(Self {
            provider,
            base_url: normalized,
            pacer: RatePacer::new(min_interval),
            allow_configured_private: true,
            _client: client,
        })
    }

    /// When `strict` is `true`, even the configured `base_url` must resolve to a
    /// globally routable public IP address.
    pub fn with_strict_public_only(mut self, strict: bool) -> Self {
        self.allow_configured_private = !strict;
        self
    }

    /// The normalized mirror base URL.
    pub fn base_url(&self) -> &Url {
        &self.base_url
    }

    /// The polite request pacer used by this client.
    pub fn pacer(&self) -> &RatePacer {
        &self.pacer
    }

    /// Appends a relative endpoint path to the configured `base_url`, preserving
    /// any path prefix configured on a reverse-proxy mirror.
    pub fn endpoint_url(&self, relative_path: &str) -> Result<Url, CoreError> {
        let base = self.base_url.as_str().trim_end_matches('/');
        let suffix = relative_path.trim_start_matches('/');
        let joined = if suffix.is_empty() {
            format!("{base}/")
        } else {
            format!("{base}/{suffix}")
        };
        Url::parse(&joined)
            .map_err(|_| CoreError::invalid(format!("{}: invalid endpoint path", self.provider)))
    }

    /// Resolves a detail link (`href`) against `base_url`, refusing links that
    /// leave the configured mirror origin.
    pub fn same_origin_url(&self, href: &str) -> Result<Url, CoreError> {
        let trimmed = href.trim();
        let target = if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
            Url::parse(trimmed).map_err(|_| {
                CoreError::invalid(format!("{}: malformed detail URL", self.provider))
            })?
        } else {
            self.endpoint_url(trimmed)?
        };
        if !same_origin(&self.base_url, &target) {
            return Err(CoreError::invalid(format!(
                "{}: detail URL leaves configured origin",
                self.provider
            )));
        }
        Ok(target)
    }

    /// Performs a politely paced, SSRF-guarded GET request returning UTF-8 text.
    pub async fn get_text(&self, url: &Url) -> Result<String, CoreError> {
        let reg = crate::common::circuit_breaker::ProviderTelemetryRegistry::global();
        let breaker_key = match (url.host_str(), url.port()) {
            (Some(h), Some(p)) => format!("{}:{h}:{p}", self.provider),
            (Some(h), None) => format!("{}:{h}", self.provider),
            _ => self.provider.to_owned(),
        };
        if !self.allow_configured_private {
            if let Some(ip) = url
                .host_str()
                .and_then(|h| h.trim_matches(['[', ']']).parse::<std::net::IpAddr>().ok())
            {
                if crate::common::net_guard::is_disallowed_ip(ip) {
                    return Err(CoreError::invalid(format!(
                        "{}: target is a private address",
                        self.provider
                    )));
                }
            }
        }
        if reg.is_provider_cooling(&breaker_key) {
            return Err(CoreError::unavailable(format!(
                "{}: temporarily cooling down after repeated errors",
                self.provider
            )));
        }
        self.pacer.wait().await;
        let started = std::time::Instant::now();
        let policy = FetchPolicy {
            allow_private_origin: self.allow_configured_private.then_some(&self.base_url),
            allow_cross_origin: true,
            api_key: None,
            max_bytes: MAX_RESPONSE_BYTES,
            content_types: &[],
        };
        let fetched = match fetch_checked(url.as_str(), &policy).await {
            Ok(val) => val,
            Err(err) => {
                let ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
                let msg = err.message();
                let status = parse_http_status_from_msg(msg);
                let is_to = msg.contains("timed out");
                reg.record_provider_outcome(
                    self.provider,
                    ms,
                    0,
                    status,
                    is_to,
                    status.is_none() && !is_to,
                );
                if let (Some(host), Some(code)) = (url.host_str(), status) {
                    reg.record_host_status(host, code);
                }
                return Err(classify_fetch_error(self.provider, err));
            }
        };
        let ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
        let text = String::from_utf8_lossy(&fetched.bytes).into_owned();
        if is_anti_bot_challenge(&text) {
            reg.record_provider_outcome(&breaker_key, ms, 0, Some(403), false, false);
            return Err(CoreError::unavailable(format!(
                "{}: mirror returned an anti-bot challenge page",
                self.provider
            )));
        }
        reg.record_provider_outcome(&breaker_key, ms, 1, None, false, false);
        if let Some(host) = url.host_str() {
            reg.record_host_status(host, 200);
        }
        Ok(text)
    }
}

/// Validates a mirror `base_url` (`http` or `https`, host present, no userinfo).
pub fn normalize_base_url(raw: &str, provider: &str) -> Result<Url, CoreError> {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return Err(CoreError::invalid(format!("{provider}: base_url is empty")));
    }
    let url = Url::parse(trimmed)
        .map_err(|_| CoreError::invalid(format!("{provider}: base_url is not a valid URL")))?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err(CoreError::invalid(format!(
            "{provider}: base_url must use http or https"
        )));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(CoreError::invalid(format!(
            "{provider}: base_url must not contain credentials"
        )));
    }
    if url.host_str().is_none() {
        return Err(CoreError::invalid(format!(
            "{provider}: base_url has no host"
        )));
    }
    Ok(url)
}

fn classify_fetch_error(provider: &str, error: CoreError) -> CoreError {
    let msg = error.message();
    if msg.contains("HTTP 429") {
        return CoreError::rate_limited(
            DEFAULT_RETRY_AFTER,
            format!("{provider}: rate limited (HTTP 429)"),
        );
    }
    if msg.contains("HTTP 500")
        || msg.contains("HTTP 502")
        || msg.contains("HTTP 503")
        || msg.contains("HTTP 504")
    {
        return CoreError::transient(format!("{provider}: {msg}"));
    }
    match error.class() {
        ErrorClass::Transient => CoreError::transient(format!("{provider}: {msg}")),
        ErrorClass::Invalid => CoreError::invalid(format!("{provider}: {msg}")),
        ErrorClass::RateLimited { retry_after } => {
            CoreError::rate_limited(*retry_after, format!("{provider}: {msg}"))
        }
        _ => CoreError::unavailable(format!("{provider}: {msg}")),
    }
}

fn is_anti_bot_challenge(body: &str) -> bool {
    let sample_end = body
        .char_indices()
        .nth(4096)
        .map_or(body.len(), |(idx, _)| idx);
    let head = body[..sample_end].to_ascii_lowercase();
    head.contains("<title>just a moment...</title>")
        || head.contains("attention required! | cloudflare")
        || head.contains("cf-browser-verification")
        || head.contains("<title>ddos-guard</title>")
}

/// Percent-encodes a URI component per RFC 3986 unreserved characters.
pub fn encode_uri_component(input: &str) -> String {
    let mut encoded = String::with_capacity(input.len() + 16);
    for byte in input.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            encoded.push(char::from(byte));
        } else {
            let _ = write!(encoded, "%{byte:02X}");
        }
    }
    encoded
}

/// Constructs a standard BitTorrent magnet URI from a validated [`InfoHash`].
pub fn build_magnet(info_hash: &InfoHash, display_name: &str) -> String {
    let mut uri = format!("magnet:?xt=urn:btih:{}", info_hash.as_str());
    let trimmed = display_name.trim();
    if !trimmed.is_empty() {
        let _ = write!(uri, "&dn={}", encode_uri_component(trimmed));
    }
    for tracker in PUBLIC_TRACKERS {
        let _ = write!(uri, "&tr={}", encode_uri_component(tracker));
    }
    uri
}

/// Parses a byte count or human-readable size string (e.g. `"1.85 GB"`,
/// `"850.5 MB"`, `"4.2 GiB"`, `"1,024 KB"`, `"1503238553"`).
pub fn parse_human_size(raw: &str) -> Option<u64> {
    let cleaned = unescape_entities(raw).replace(',', "");
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Ok(exact) = trimmed.parse::<u64>() {
        return Some(exact);
    }
    let mut parts = trimmed.split_whitespace();
    let first = parts.next()?;
    let split_at = first
        .find(|ch: char| !ch.is_ascii_digit() && ch != '.')
        .unwrap_or(first.len());
    let (num_str, inline_unit) = first.split_at(split_at);
    let value: f64 = num_str.parse().ok()?;
    if !value.is_finite() || value < 0.0 {
        return None;
    }
    let unit = if inline_unit.is_empty() {
        parts.next().unwrap_or("B")
    } else {
        inline_unit
    };
    let multiplier: f64 = match unit.to_ascii_uppercase().as_str() {
        "B" | "BYTE" | "BYTES" => 1.0,
        "KB" | "KIB" | "K" => 1024.0,
        "MB" | "MIB" | "M" => 1024.0 * 1024.0,
        "GB" | "GIB" | "G" => 1024.0 * 1024.0 * 1024.0,
        "TB" | "TIB" | "T" => 1024.0 * 1024.0 * 1024.0 * 1024.0,
        _ => return None,
    };
    let bytes = value * multiplier;
    if !bytes.is_finite() || bytes < 0.0 || bytes > (u64::MAX as f64) {
        return None;
    }
    Some(bytes.round() as u64)
}

/// Strips an outer `<![CDATA[...]]>` wrapper if present.
pub fn strip_cdata(input: &str) -> &str {
    let trimmed = input.trim();
    trimmed
        .strip_prefix("<![CDATA[")
        .and_then(|inner| inner.strip_suffix("]]>"))
        .map_or(trimmed, str::trim)
}

/// Unescapes common XML/HTML character entities and strips `<![CDATA[...]]>`.
pub fn unescape_entities(input: &str) -> String {
    strip_cdata(input)
        .replace("&amp;", "&")
        .replace("&#38;", "&")
        .replace("&#x26;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#34;", "\"")
        .replace("&#39;", "'")
        .replace("&#x27;", "'")
        .replace("&apos;", "'")
        .replace("&nbsp;", " ")
        .replace("&#160;", " ")
}

/// Normalizes an IMDB identifier into canonical `"tt<digits>"` form.
pub fn normalize_imdb_tt(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    let digits = trimmed
        .strip_prefix("tt")
        .or_else(|| trimmed.strip_prefix("TT"))
        .or_else(|| trimmed.strip_prefix("Tt"))
        .or_else(|| trimmed.strip_prefix("tT"))
        .unwrap_or(trimmed);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    if digits.bytes().all(|b| b == b'0') {
        return None;
    }
    Some(format!("tt{digits}"))
}

/// Normalizes a title into lowercase alphanumeric words (collapsing apostrophes).
pub fn normalize_words(text: &str) -> Vec<String> {
    let collapsed = text.replace(['\'', '\u{2019}'], "");
    collapsed
        .split(|ch: char| !ch.is_alphanumeric())
        .filter(|part| !part.is_empty())
        .map(str::to_lowercase)
        .collect()
}

/// Returns `true` when `candidate_title` matches `query.media.title` or one of
/// `query.aliases` using ordered word matching (strict for RSS feeds).
pub fn title_matches_query(candidate_title: &str, query: &SearchQuery) -> bool {
    let candidate_words = normalize_words(candidate_title);
    let mut titles = Vec::with_capacity(1 + query.aliases.len());
    if !query.media.title.trim().is_empty() {
        titles.push(query.media.title.as_str());
    }
    for alias in &query.aliases {
        if !alias.trim().is_empty() {
            titles.push(alias.as_str());
        }
    }
    if titles.is_empty() {
        return true;
    }
    titles.into_iter().any(|wanted| {
        let wanted_words = normalize_words(wanted);
        !wanted_words.is_empty() && words_appear_in_order(&wanted_words, &candidate_words)
    })
}

fn words_appear_in_order(wanted: &[String], candidate: &[String]) -> bool {
    let mut cursor = 0usize;
    for word in wanted {
        match candidate[cursor..].iter().position(|c| c == word) {
            Some(offset) => cursor += offset + 1,
            None => return false,
        }
    }
    true
}

fn parse_http_status_from_msg(msg: &str) -> Option<u16> {
    let idx = msg.find("HTTP ")?;
    let rest = &msg[idx + 5..];
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse::<u16>().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn human_sizes_parse_across_units_and_inline_formats() {
        assert_eq!(parse_human_size("1503238553"), Some(1_503_238_553));
        assert_eq!(parse_human_size("512 B"), Some(512));
        assert_eq!(parse_human_size("1,024 KB"), Some(1_048_576));
        assert_eq!(parse_human_size("850.5 MB"), Some(891_813_888));
        assert_eq!(parse_human_size("1.5 GB"), Some(1_610_612_736));
        assert_eq!(parse_human_size("2 GiB"), Some(2_147_483_648));
        assert_eq!(parse_human_size("1.25TB"), Some(1_374_389_534_720));
        assert_eq!(parse_human_size("7.6&nbsp;GB 312"), Some(8_160_437_862));
        assert_eq!(parse_human_size(""), None);
        assert_eq!(parse_human_size("unknown"), None);
    }

    #[test]
    fn magnet_builder_produces_valid_round_tripping_btih_uris() {
        let hash = InfoHash::parse("ABCDEF0123456789ABCDEF0123456789ABCDEF01").unwrap();
        let magnet = build_magnet(&hash, "Inception (2010) 1080p BluRay x264-YTS");
        assert!(magnet.starts_with("magnet:?xt=urn:btih:abcdef0123456789abcdef0123456789abcdef01"));
        assert!(magnet.contains("&dn=Inception%20%282010%29%201080p%20BluRay%20x264-YTS"));
        assert!(magnet.contains("&tr=udp%3A%2F%2Ftracker.opentrackr.org%3A1337%2Fannounce"));
        assert_eq!(InfoHash::from_magnet(&magnet), Some(hash));
    }

    #[test]
    fn imdb_normalization_and_base_url_validation() {
        assert_eq!(normalize_imdb_tt("tt1375666").as_deref(), Some("tt1375666"));
        assert_eq!(normalize_imdb_tt("0903747").as_deref(), Some("tt0903747"));
        assert_eq!(normalize_imdb_tt("tt0000000"), None);
        assert_eq!(normalize_imdb_tt("abc"), None);

        assert!(normalize_base_url("https://yts.mx/", "YTS").is_ok());
        assert!(normalize_base_url("ftp://yts.mx", "YTS").is_err());
        assert!(normalize_base_url("https://user:pass@yts.mx", "YTS").is_err());
        assert!(normalize_base_url("", "YTS").is_err());
    }

    #[tokio::test(start_paused = true)]
    async fn rate_pacer_clamps_to_1500ms_and_spaces_concurrent_callers() {
        let pacer = RatePacer::new(Duration::from_millis(100));
        assert_eq!(pacer.interval(), Duration::from_millis(1500));

        let start = tokio::time::Instant::now();
        pacer.wait().await;
        assert_eq!(start.elapsed(), Duration::ZERO);

        let p1 = pacer.clone();
        let p2 = pacer.clone();
        let (t1, t2) = tokio::join!(
            async move {
                p1.wait().await;
                start.elapsed()
            },
            async move {
                p2.wait().await;
                start.elapsed()
            }
        );
        let (first, second) = if t1 <= t2 { (t1, t2) } else { (t2, t1) };
        assert_eq!(first, Duration::from_millis(1500));
        assert_eq!(second, Duration::from_millis(3000));
    }
}
