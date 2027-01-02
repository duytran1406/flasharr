//! Built-in zero-Prowlarr public anime tracker plugins (`Nyaa` and `SubsPlease`).
//!
//! Each adapter provides:
//! - [`PluginDescriptor`](flasharr_core::app::plugins::PluginDescriptor) for zero-config or
//!   mirror-customized registration in the plugin registry.
//! - [`SearchSource`](flasharr_core::ports::SearchSource) for movie, episode, and season-pack
//!   anime searches with polite inter-request pacing (`>= 1500 ms`).
//! - [`ProviderHealth`](flasharr_core::ports::ProviderHealth) probing the tracker's live feed.
//! - [`AnimeRssReader`] attached to `PluginInstance::extensions` under
//!   [`ANIME_RSS_EXTENSION_KEY`] (as well as tracker-specific keys) so background RSS sync
//!   loops can poll recent releases directly without Prowlarr.

pub mod descriptors;
pub mod nyaa;
pub mod subsplease;

use std::{
    collections::HashSet,
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use async_trait::async_trait;
use flasharr_core::{
    domain::{
        locator::{Locator, TorrentSource},
        release::build_magnet_url,
        CoreError, ErrorClass, InfoHash, SensitiveUrl,
    },
    ports::RawCandidate,
};
use reqwest::{Client, Url};

use crate::common::{
    http::{
        build_client_with_options, ClientBuildOptions, EgressRoute, HttpProfile, RedirectRule,
        TransportMode,
    },
    net_guard::{fetch_checked, FetchPolicy},
};

pub use descriptors::{descriptors, nyaa_descriptor, subsplease_descriptor};
pub use nyaa::{
    NyaaConfig, NyaaFilter, NyaaSource, DEFAULT_BASE_URL as NYAA_DEFAULT_BASE_URL,
    DEFAULT_CATEGORY as NYAA_DEFAULT_CATEGORY, NYAA_RSS_EXTENSION_KEY, PLUGIN as NYAA_PLUGIN,
};
pub use subsplease::{
    SubsPleaseConfig, SubsPleaseResolution, SubsPleaseSource,
    DEFAULT_BASE_URL as SUBSPLEASE_DEFAULT_BASE_URL,
    DEFAULT_RESOLUTION as SUBSPLEASE_DEFAULT_RESOLUTION, PLUGIN as SUBSPLEASE_PLUGIN,
    SUBSPLEASE_RSS_EXTENSION_KEY,
};

/// Minimum polite inter-request delay across built-in public anime trackers (`1500 ms`).
pub const MIN_POLITE_GAP_MS: u64 = 1500;
/// Minimum polite inter-request [`Duration`] (`1500 ms`).
pub const MIN_POLITE_GAP: Duration = Duration::from_millis(MIN_POLITE_GAP_MS);
/// Extension key in [`PluginInstance::extensions`](flasharr_core::app::plugins::PluginInstance)
/// holding an `Arc<AnimeRssReader>` for both `nyaa` and `subsplease` instances.
pub const ANIME_RSS_EXTENSION_KEY: &str = "anime_tracker_rss";

/// Upper bound on tracker XML/JSON response payloads (`4 MiB`).
const MAX_RESPONSE_BYTES: u64 = 4 * 1024 * 1024;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const DEFAULT_RETRY_AFTER: Duration = Duration::from_secs(60);
const USER_AGENT: &str = concat!("Flasharr/", env!("CARGO_PKG_VERSION"));

/// One release entry parsed from a public anime tracker's RSS feed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnimeRssItem {
    pub guid: Option<String>,
    pub title: String,
    pub locator: Locator,
    pub size_bytes: Option<u64>,
    pub seeders: Option<u32>,
    pub leechers: Option<u32>,
    pub info_hash: Option<InfoHash>,
    pub published_at: Option<String>,
    pub origin_label: Option<String>,
}

impl AnimeRssItem {
    /// Converts this RSS feed entry into a [`RawCandidate`] for search or RSS ingestion.
    pub fn into_candidate(self) -> RawCandidate {
        RawCandidate {
            name: self.title,
            file_name: None,
            size_bytes: self.size_bytes,
            locator: self.locator,
            info_hash: self.info_hash,
            seeders: self.seeders,
            origin_label: self.origin_label,
            cache_hint: None,
            files: Vec::new(),
        }
    }
}

/// Trait implemented by anime tracker sources that expose a recent-releases RSS feed.
#[async_trait]
pub trait AnimeRssFeed: Send + Sync {
    /// Polls the tracker's recent-releases RSS feed once, obeying polite pacing.
    async fn fetch_rss(&self) -> Result<Vec<AnimeRssItem>, CoreError>;
}

/// Concrete extension wrapper registered in `PluginInstance::extensions` under
/// [`ANIME_RSS_EXTENSION_KEY`] so callers can downcast uniformly across anime trackers.
#[derive(Clone)]
pub struct AnimeRssReader {
    feed: Arc<dyn AnimeRssFeed>,
}

impl AnimeRssReader {
    /// Wraps an [`AnimeRssFeed`] implementation.
    pub fn new(feed: Arc<dyn AnimeRssFeed>) -> Self {
        Self { feed }
    }

    /// Fetches typed recent RSS items from the underlying tracker.
    pub async fn fetch_rss(&self) -> Result<Vec<AnimeRssItem>, CoreError> {
        self.feed.fetch_rss().await
    }

    /// Fetches recent RSS items directly as deduplicated [`RawCandidate`]s.
    pub async fn fetch_candidates(&self) -> Result<Vec<RawCandidate>, CoreError> {
        let items = self.feed.fetch_rss().await?;
        Ok(dedupe_candidates(
            items.into_iter().map(AnimeRssItem::into_candidate),
        ))
    }
}

/// Per-instance polite request pacer and `429` backoff gate.
///
/// Reserves monotonic time slots under a short critical section and sleeps outside the
/// lock, guaranteeing every outbound request on an instance is spaced by at least
/// `min_gap` (`>= 1500 ms`) even when concurrent searches run in parallel.
pub(crate) struct PolitePacer {
    provider: &'static str,
    min_gap: Duration,
    state: Mutex<PacerState>,
}

#[derive(Default)]
struct PacerState {
    next_allowed: Option<tokio::time::Instant>,
    backoff_until: Option<tokio::time::Instant>,
}

impl PolitePacer {
    pub(crate) fn new(provider: &'static str, requested_gap: Duration) -> Self {
        Self {
            provider,
            min_gap: requested_gap.max(MIN_POLITE_GAP),
            state: Mutex::new(PacerState::default()),
        }
    }

    pub(crate) fn min_gap(&self) -> Duration {
        self.min_gap
    }

    pub(crate) async fn acquire(&self) -> Result<(), CoreError> {
        let wait_until = {
            let mut guard = self.state.lock().unwrap_or_else(PoisonError::into_inner);
            let now = tokio::time::Instant::now();
            if let Some(until) = guard.backoff_until {
                if now < until {
                    let retry_after = until.saturating_duration_since(now);
                    return Err(CoreError::rate_limited(
                        retry_after,
                        format!("{}: rate-limit backoff active", self.provider),
                    ));
                }
                guard.backoff_until = None;
            }
            let scheduled = match guard.next_allowed {
                Some(next) if next > now => next,
                _ => now,
            };
            guard.next_allowed = Some(scheduled + self.min_gap);
            (scheduled > now).then_some(scheduled)
        };
        if let Some(deadline) = wait_until {
            tokio::time::sleep_until(deadline).await;
        }
        Ok(())
    }

    pub(crate) fn record_rate_limit(&self, retry_after: Duration) {
        let mut guard = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let until = tokio::time::Instant::now() + retry_after;
        guard.backoff_until = Some(until);
        if guard.next_allowed.is_none_or(|next| next < until) {
            guard.next_allowed = Some(until);
        }
    }
}

/// Shared guarded HTTP helper used by `Nyaa` and `SubsPlease`.
#[derive(Clone)]
pub(crate) struct TrackerHttp {
    inner: Arc<TrackerHttpInner>,
}

struct TrackerHttpInner {
    provider: &'static str,
    base: Url,
    _client: Client,
    pacer: PolitePacer,
    strict_public_ips: bool,
}

impl TrackerHttp {
    pub(crate) fn new(
        provider: &'static str,
        profile_name: &'static str,
        base_raw: &str,
        min_gap: Duration,
        strict_public_ips: bool,
    ) -> Result<Self, CoreError> {
        let base = normalize_base_url(provider, base_raw)?;
        let profile = HttpProfile {
            name: profile_name,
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
            inner: Arc::new(TrackerHttpInner {
                provider,
                base,
                _client: client,
                pacer: PolitePacer::new(provider, min_gap),
                strict_public_ips,
            }),
        })
    }

    pub(crate) fn base(&self) -> &Url {
        &self.inner.base
    }

    pub(crate) fn pacer(&self) -> &PolitePacer {
        &self.inner.pacer
    }

    pub(crate) fn endpoint(&self, sub_path: &str) -> Result<Url, CoreError> {
        endpoint_url(self.inner.provider, &self.inner.base, sub_path)
    }

    pub(crate) async fn fetch_text(&self, url: &Url) -> Result<String, CoreError> {
        let reg = crate::common::circuit_breaker::ProviderTelemetryRegistry::global();
        let breaker_key = match (url.host_str(), url.port()) {
            (Some(h), Some(p)) => format!("{}:{h}:{p}", self.inner.provider),
            (Some(h), None) => format!("{}:{h}", self.inner.provider),
            _ => self.inner.provider.to_owned(),
        };
        if self.inner.strict_public_ips {
            if let Some(ip) = url
                .host_str()
                .and_then(|h| h.trim_matches(['[', ']']).parse::<std::net::IpAddr>().ok())
            {
                if crate::common::net_guard::is_disallowed_ip(ip) {
                    return Err(CoreError::invalid(format!(
                        "{}: target is a private address",
                        self.inner.provider
                    )));
                }
            }
        }
        if reg.is_provider_cooling(&breaker_key) {
            return Err(CoreError::unavailable(format!(
                "{}: temporarily cooling down after repeated errors",
                self.inner.provider
            )));
        }
        self.inner.pacer.acquire().await?;
        let started = std::time::Instant::now();
        let policy = FetchPolicy {
            allow_private_origin: (!self.inner.strict_public_ips).then_some(&self.inner.base),
            allow_cross_origin: false,
            api_key: None,
            max_bytes: MAX_RESPONSE_BYTES,
            content_types: &[],
        };
        let fetched = match fetch_checked(url.as_str(), &policy).await {
            Ok(fetched) => fetched,
            Err(error) => {
                let ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
                let msg = error.message();
                let status = parse_anime_http_status(msg);
                let is_to = msg.contains("timed out");
                if !matches!(error.class(), ErrorClass::Invalid) {
                    reg.record_provider_outcome(
                        &breaker_key,
                        ms,
                        0,
                        status,
                        is_to,
                        status.is_none() && !is_to,
                    );
                }
                if let (Some(host), Some(code)) = (url.host_str(), status) {
                    reg.record_host_status(host, code);
                }
                let classified = classify_fetch_error(self.inner.provider, error);
                if let ErrorClass::RateLimited { retry_after } = classified.class() {
                    self.inner.pacer.record_rate_limit(*retry_after);
                }
                return Err(classified);
            }
        };
        let ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
        reg.record_provider_outcome(&breaker_key, ms, 1, None, false, false);
        if let Some(host) = url.host_str() {
            reg.record_host_status(host, 200);
        }
        String::from_utf8(fetched.bytes).map_err(|_| {
            CoreError::unavailable(format!(
                "{}: response body is not valid UTF-8",
                self.inner.provider
            ))
        })
    }
}

/// Validates and normalizes a tracker mirror/base URL (`http` or `https`, no credentials,
/// no query or fragment).
pub(crate) fn normalize_base_url(provider: &str, raw: &str) -> Result<Url, CoreError> {
    let trimmed = raw.trim().trim_end_matches('/');
    let bad = || CoreError::invalid(format!("{provider}: the base URL is not valid"));
    if trimmed.is_empty() {
        return Err(bad());
    }
    let url = Url::parse(trimmed).map_err(|_| bad())?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err(bad());
    }
    if url.host_str().is_none() || !url.username().is_empty() || url.password().is_some() {
        return Err(bad());
    }
    if url.query().is_some() || url.fragment().is_some() {
        return Err(bad());
    }
    Ok(url)
}

/// Appends `sub_path` (such as `"/"`, `"/api/"`, or `"/rss/"`) onto `base`, preserving any
/// reverse-proxy path prefix on `base`.
pub(crate) fn endpoint_url(provider: &str, base: &Url, sub_path: &str) -> Result<Url, CoreError> {
    let mut out = base.clone();
    let prefix = out.path().trim_end_matches('/');
    let suffix = sub_path.trim_start_matches('/');
    let combined = if suffix.is_empty() {
        format!("{prefix}/")
    } else {
        format!("{prefix}/{suffix}")
    };
    out.set_path(&combined);
    out.set_query(None);
    out.set_fragment(None);
    if out.host_str().is_none() {
        return Err(CoreError::invalid(format!(
            "{provider}: invalid endpoint URL"
        )));
    }
    Ok(out)
}

/// Maps `common::net_guard::fetch_checked` errors into provider-labeled [`CoreError`] classes
/// (`429` -> `RateLimited`, `5xx` -> `Transient`, `4xx` -> `Unavailable`, SSRF -> `Invalid`).
pub(crate) fn classify_fetch_error(provider: &str, error: CoreError) -> CoreError {
    let msg = error.message();
    if let Some(code_str) = msg.strip_prefix("the fetch answered HTTP ") {
        if let Ok(code) = code_str.trim().parse::<u16>() {
            return match code {
                429 => CoreError::rate_limited(
                    DEFAULT_RETRY_AFTER,
                    format!("{provider}: tracker asked to slow down (HTTP 429)"),
                ),
                500..=599 => {
                    CoreError::transient(format!("{provider}: tracker server error (HTTP {code})"))
                }
                401 | 403 => CoreError::unavailable(format!(
                    "{provider}: tracker rejected access (HTTP {code})"
                )),
                _ => CoreError::unavailable(format!("{provider}: tracker answered HTTP {code}")),
            };
        }
    }
    let clean = msg.strip_prefix("indexer: ").unwrap_or(msg);
    CoreError::new(error.class().clone(), format!("{provider}: {clean}"))
}

/// Builds a canonical `magnet:?xt=urn:btih:<hash>&dn=<encoded>` URI and [`Locator`].
pub(crate) fn magnet_locator(info_hash: &InfoHash, title: &str) -> Locator {
    let uri = build_canonical_magnet(info_hash, title);
    Locator::Torrent {
        info_hash: Some(info_hash.clone()),
        source: TorrentSource::Magnet {
            uri: SensitiveUrl::new(uri),
        },
    }
}

/// Builds a canonical `magnet:?xt=urn:btih:<40-hex>&dn=<encoded-title>` string.
pub fn build_canonical_magnet(info_hash: &InfoHash, title: &str) -> String {
    build_magnet_url(info_hash.as_str(), Some(title))
        .unwrap_or_else(|| format!("magnet:?xt=urn:btih:{}", info_hash.as_str()))
}

/// Parses human-readable byte sizes such as `"1.4 GiB"`, `"850.2 MiB"`, `"512 KiB"`,
/// `"1.5 GB"`, `"1024 Bytes"`, or plain byte integers `"1503238554"` into exact `u64` bytes.
pub fn parse_human_size(raw: &str) -> Option<u64> {
    let cleaned = raw.trim().replace(',', "");
    if cleaned.is_empty() {
        return None;
    }
    let split_at = cleaned
        .find(|ch: char| !(ch.is_ascii_digit() || ch == '.' || ch == '+' || ch == '-'))
        .unwrap_or(cleaned.len());
    let num_part = cleaned.get(..split_at)?.trim();
    let unit_part = cleaned.get(split_at..)?.trim().to_ascii_lowercase();
    if num_part.is_empty() || num_part.starts_with('-') {
        return None;
    }
    let multiplier: u64 = match unit_part.as_str() {
        "" | "b" | "byte" | "bytes" => 1,
        "kib" => 1024,
        "mib" => 1024_u64.pow(2),
        "gib" => 1024_u64.pow(3),
        "tib" => 1024_u64.pow(4),
        "kb" => 1_000,
        "mb" => 1_000_000,
        "gb" => 1_000_000_000,
        "tb" => 1_000_000_000_000,
        _ => return None,
    };
    if !num_part.contains('.') {
        let whole = num_part.parse::<u64>().ok()?;
        return whole.checked_mul(multiplier);
    }
    let value = num_part.parse::<f64>().ok()?;
    if !value.is_finite() || value < 0.0 {
        return None;
    }
    let scaled = (value * (multiplier as f64)).round();
    if !scaled.is_finite() || scaled < 0.0 || scaled > (u64::MAX as f64) {
        return None;
    }
    Some(scaled as u64)
}

/// Extracts exact byte length from a magnet URI's `xl=` (`eXact Length`) query parameter.
pub(crate) fn extract_magnet_xl(magnet: &str) -> Option<u64> {
    let query = magnet.strip_prefix("magnet:?")?;
    let without_fragment = query.split('#').next().unwrap_or(query);
    for pair in without_fragment.split('&') {
        let Some((key, value)) = pair.split_once('=') else {
            continue;
        };
        if key.eq_ignore_ascii_case("xl") {
            if let Ok(bytes) = value.trim().parse::<u64>() {
                return Some(bytes);
            }
        }
    }
    None
}

/// Deduplicates [`RawCandidate`]s by `info_hash` when known, else lowercased `name` + `size_bytes`.
pub(crate) fn dedupe_candidates(
    items: impl IntoIterator<Item = RawCandidate>,
) -> Vec<RawCandidate> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for item in items {
        let key = match &item.info_hash {
            Some(hash) => format!("btih:{hash}"),
            None => format!(
                "{}:{}",
                item.name.to_ascii_lowercase(),
                item.size_bytes.unwrap_or(0)
            ),
        };
        if seen.insert(key) {
            out.push(item);
        }
    }
    out
}

/// True when `xml` looks like an RSS 2.0 or Atom XML feed (rejecting HTML pages).
pub(crate) fn looks_like_rss_feed(xml: &str) -> bool {
    let lower = xml.to_ascii_lowercase();
    let has_feed_root =
        lower.contains("<rss") || lower.contains("<channel") || lower.contains("<feed");
    let is_html_only =
        (lower.contains("<!doctype html") || lower.contains("<html")) && !has_feed_root;
    has_feed_root && !is_html_only
}

/// Slices every `<item ...>...</item>` element out of an RSS XML document.
pub(crate) fn item_slices(xml: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut rest = xml;
    while let Some(pos) = find_open_tag(rest, "item") {
        let from_item = &rest[pos..];
        let Some(end) = from_item.find("</item>") else {
            break;
        };
        let slice_end = end + "</item>".len();
        out.push(&from_item[..slice_end]);
        rest = &from_item[slice_end..];
    }
    out
}

/// Reads the inner text of `<tag ...>...</tag>`, decoding CDATA sections and XML entities.
pub(crate) fn tag_text(xml: &str, tag: &str) -> Option<String> {
    let start = find_open_tag(xml, tag)?;
    let after_open = &xml[start + 1 + tag.len()..];
    let gt = after_open.find('>')?;
    if after_open[..gt].trim_end().ends_with('/') {
        return Some(String::new());
    }
    let body_and_rest = &after_open[gt + 1..];
    let close = format!("</{tag}>");
    let end = body_and_rest.find(&close)?;
    Some(decode_xml_content(body_and_rest[..end].trim()))
}

/// Reads `attribute="value"` or `attribute='value'` from `<tag ...>`.
pub(crate) fn tag_attr(xml: &str, tag: &str, attribute: &str) -> Option<String> {
    let start = find_open_tag(xml, tag)?;
    let rest = &xml[start..];
    let end = rest.find('>')?;
    let head = &rest[..end];
    for quote in ['"', '\''] {
        let needle = format!("{attribute}={quote}");
        if let Some(pos) = head.find(&needle) {
            let after = &head[pos + needle.len()..];
            let close_quote = after.find(quote)?;
            return Some(unescape_xml(&after[..close_quote]));
        }
    }
    None
}

fn find_open_tag(xml: &str, tag: &str) -> Option<usize> {
    let pattern = format!("<{tag}");
    let mut offset = 0;
    while let Some(rel) = xml[offset..].find(&pattern) {
        let abs = offset + rel;
        let next = xml.as_bytes().get(abs + pattern.len()).copied();
        if matches!(next, Some(b'>' | b'/' | b' ' | b'\t' | b'\r' | b'\n')) {
            return Some(abs);
        }
        offset = abs + pattern.len();
    }
    None
}

/// Decodes mixed CDATA + entity-encoded XML element content without double-decoding CDATA.
pub(crate) fn decode_xml_content(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(cdata_start) = rest.find("<![CDATA[") {
        out.push_str(&unescape_xml(&rest[..cdata_start]));
        let after = &rest[cdata_start + "<![CDATA[".len()..];
        if let Some(cdata_end) = after.find("]]>") {
            out.push_str(&after[..cdata_end]);
            rest = &after[cdata_end + "]]>".len()..];
        } else {
            out.push_str(after);
            return out;
        }
    }
    out.push_str(&unescape_xml(rest));
    out
}

/// Single-pass XML named & numeric character reference decoder (`&amp;`, `&#34;`, `&#x27;`, ...).
pub(crate) fn unescape_xml(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp + 1..];
        if let Some(semi) = after.find(';') {
            let entity = &after[..semi];
            if let Some(decoded) = decode_entity(entity) {
                out.push(decoded);
                rest = &after[semi + 1..];
                continue;
            }
        }
        out.push('&');
        rest = after;
    }
    out.push_str(rest);
    out
}

fn decode_entity(entity: &str) -> Option<char> {
    match entity {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        _ if entity.starts_with("#x") || entity.starts_with("#X") => {
            u32::from_str_radix(&entity[2..], 16)
                .ok()
                .and_then(char::from_u32)
        }
        _ if entity.starts_with('#') => entity[1..].parse::<u32>().ok().and_then(char::from_u32),
        _ => None,
    }
}

fn parse_anime_http_status(msg: &str) -> Option<u16> {
    let idx = msg.find("HTTP ")?;
    let digits: String = msg[idx + 5..]
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect();
    digits.parse::<u16>().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_human_sizes_across_iec_si_and_plain_bytes() {
        assert_eq!(parse_human_size("1.4 GiB"), Some(1_503_238_554));
        assert_eq!(parse_human_size("850.2 MiB"), Some(891_499_315));
        assert_eq!(parse_human_size("1 GiB"), Some(1_073_741_824));
        assert_eq!(parse_human_size("512 KiB"), Some(524_288));
        assert_eq!(parse_human_size("2 TiB"), Some(2_199_023_255_552));
        assert_eq!(parse_human_size("1,024 MiB"), Some(1_073_741_824));
        assert_eq!(parse_human_size("850.2MiB"), Some(891_499_315));
        assert_eq!(parse_human_size("1.5 GB"), Some(1_500_000_000));
        assert_eq!(parse_human_size("500 MB"), Some(500_000_000));
        assert_eq!(parse_human_size("0 Bytes"), Some(0));
        assert_eq!(parse_human_size("1048576"), Some(1_048_576));
        assert_eq!(parse_human_size(""), None);
        assert_eq!(parse_human_size("-10 MiB"), None);
        assert_eq!(parse_human_size("12 ZiB"), None);
    }

    #[test]
    fn decodes_xml_entities_cdata_and_prefix_colliding_tags() {
        let xml = r#"<item>
            <title><![CDATA[[Group] A & B]]>&#32;&amp;&#32;&#34;Quote&#34;&#32;&#x2605;</title>
            <nyaa:categoryId>1_2</nyaa:categoryId>
            <nyaa:category>Anime - English-translated</nyaa:category>
            <enclosure url="https://nyaa.si/download/1.torrent?a=1&amp;b=2" length="2048"/>
        </item>"#;
        assert_eq!(
            tag_text(xml, "title").as_deref(),
            Some("[Group] A & B & \"Quote\" ★")
        );
        assert_eq!(tag_text(xml, "nyaa:categoryId").as_deref(), Some("1_2"));
        assert_eq!(
            tag_text(xml, "nyaa:category").as_deref(),
            Some("Anime - English-translated")
        );
        assert_eq!(
            tag_attr(xml, "enclosure", "url").as_deref(),
            Some("https://nyaa.si/download/1.torrent?a=1&b=2")
        );
        // Single-pass decoder never double-decodes `&amp;lt;`.
        assert_eq!(unescape_xml("&amp;lt;tag&amp;gt;"), "&lt;tag&gt;");
    }

    #[test]
    fn canonical_magnet_and_xl_extraction_work() {
        let hash = InfoHash::parse("A1B2C3D4E5F60718293A4B5C6D7E8F9012345678").unwrap();
        let magnet = build_canonical_magnet(&hash, "[SubsPlease] Frieren - 01 (1080p)");
        assert!(
            magnet.starts_with("magnet:?xt=urn:btih:a1b2c3d4e5f60718293a4b5c6d7e8f9012345678&dn=")
        );
        assert!(magnet.contains("Frieren"));
        let with_xl = format!("{magnet}&xl=1468006400&tr=http%3A%2F%2Ftracker");
        assert_eq!(extract_magnet_xl(&with_xl), Some(1_468_006_400));
    }

    #[test]
    fn classifies_http_status_and_preserves_subpath_endpoints() {
        let rate = classify_fetch_error(
            "Nyaa",
            CoreError::unavailable("the fetch answered HTTP 429"),
        );
        assert!(matches!(rate.class(), ErrorClass::RateLimited { .. }));
        let server = classify_fetch_error(
            "SubsPlease",
            CoreError::unavailable("the fetch answered HTTP 503"),
        );
        assert_eq!(server.class(), &ErrorClass::Transient);
        let denied = classify_fetch_error(
            "Nyaa",
            CoreError::unavailable("the fetch answered HTTP 403"),
        );
        assert_eq!(denied.class(), &ErrorClass::Unavailable);

        let base = normalize_base_url("Nyaa", "https://mirror.example/nyaa/").unwrap();
        assert_eq!(
            endpoint_url("Nyaa", &base, "/api/").unwrap().as_str(),
            "https://mirror.example/nyaa/api/"
        );
        assert!(normalize_base_url("Nyaa", "https://user:pw@nyaa.si").is_err());
        assert!(normalize_base_url("Nyaa", "magnet:?xt=urn:btih:abc").is_err());
    }

    #[tokio::test(start_paused = true)]
    async fn polite_pacer_enforces_at_least_1500ms_gap_and_429_backoff() {
        // Even if someone passes 10ms, the pacer clamps to >= 1500ms.
        let pacer = Arc::new(PolitePacer::new("Nyaa", Duration::from_millis(10)));
        assert_eq!(pacer.min_gap(), MIN_POLITE_GAP);

        let start = tokio::time::Instant::now();
        pacer.acquire().await.unwrap();
        assert_eq!(start.elapsed(), Duration::ZERO);

        pacer.acquire().await.unwrap();
        assert_eq!(start.elapsed(), Duration::from_millis(1500));

        pacer.acquire().await.unwrap();
        assert_eq!(start.elapsed(), Duration::from_millis(3000));

        // Recording a 429 rate-limit blocks immediate calls with RateLimited.
        pacer.record_rate_limit(Duration::from_secs(30));
        let err = pacer.acquire().await.unwrap_err();
        assert!(matches!(err.class(), ErrorClass::RateLimited { .. }));

        tokio::time::advance(Duration::from_secs(30)).await;
        pacer.acquire().await.unwrap();
    }
}
