//! Direct Torznab, Newznab, and Plain-RSS HTTP client over [`crate::common::net_guard`].
//!
//! Every request passes through [`TrackerPacer::acquire`] first (enforcing
//! per-instance `min_gap_ms` spacing and failing fast when the circuit breaker
//! is open) and then [`crate::common::net_guard::fetch_checked`] (enforcing DNS
//! pinning, SSRF checks, redirect hygiene, timeouts, and a 4 MiB body limit).
//! Error messages never contain URLs, query parameters, or API keys.

use std::sync::Arc;

use flasharr_core::{
    domain::{CoreError, ErrorClass},
    ports::Secret,
};
use reqwest::Url;

use super::{
    pacing::{PacingConfig, TrackerPacer},
    xml::{
        parse_caps_document, parse_feed_document, FeedFormat, ParsedCaps, ParsedFeed, RssFeedItem,
        TorznabCaps, TorznabXmlError,
    },
};
use crate::common::net_guard::{fetch_checked, FetchPolicy};

/// Upper bound on an XML response body from a Torznab/Newznab/RSS feed (4 MiB).
pub const MAX_FEED_BYTES: u64 = 4 * 1024 * 1024;

/// Configuration used to construct a [`TorznabClient`].
#[derive(Debug, Clone)]
pub struct TorznabClientConfig {
    pub url: String,
    pub api_key: Option<Secret>,
    pub format: FeedFormat,
    pub categories: Option<String>,
    pub pacing: PacingConfig,
    /// When `true` (the default), the configured indexer origin itself may
    /// resolve to a LAN/loopback address (for self-hosted Jackett/Prowlarr or
    /// local contract tests), while cross-origin redirects remain strictly
    /// public-only. Set to `false` to require public IPs even on the origin.
    pub allow_private_origin: bool,
}

#[derive(Debug)]
struct Inner {
    base: Url,
    api_key: Option<Secret>,
    format: FeedFormat,
    categories: Option<String>,
    pacer: TrackerPacer,
    allow_private_origin: bool,
}

/// Asynchronous Torznab / Newznab / Plain-RSS feed client.
#[derive(Debug, Clone)]
pub struct TorznabClient {
    inner: Arc<Inner>,
}

impl TorznabClient {
    /// Validates `url` and `api_key` and constructs a client with `min_gap_ms` pacing.
    /// Performs no network I/O.
    pub fn new(
        url: &str,
        api_key: Option<Secret>,
        format: FeedFormat,
        categories: Option<String>,
        min_gap_ms: u64,
    ) -> Result<Self, CoreError> {
        Self::with_config(TorznabClientConfig {
            url: url.to_owned(),
            api_key,
            format,
            categories,
            pacing: PacingConfig::with_min_gap_ms(min_gap_ms),
            allow_private_origin: true,
        })
    }

    /// Builds a client from an explicit [`TorznabClientConfig`]. Performs no network I/O.
    pub fn with_config(config: TorznabClientConfig) -> Result<Self, CoreError> {
        let base = normalize_endpoint_url(&config.url)?;
        let api_key = normalize_api_key(config.api_key)?;
        let categories = config
            .categories
            .map(|c| c.trim().to_owned())
            .filter(|c| !c.is_empty());
        Ok(Self {
            inner: Arc::new(Inner {
                base,
                api_key,
                format: config.format,
                categories,
                pacer: TrackerPacer::new(config.pacing),
                allow_private_origin: config.allow_private_origin,
            }),
        })
    }

    /// Controls whether the configured origin may resolve to private/loopback IPs.
    pub fn with_private_origin(self, allow_private_origin: bool) -> Self {
        Self {
            inner: Arc::new(Inner {
                base: self.inner.base.clone(),
                api_key: self.inner.api_key.clone(),
                format: self.inner.format,
                categories: self.inner.categories.clone(),
                pacer: self.inner.pacer.clone(),
                allow_private_origin,
            }),
        }
    }

    /// Normalized feed/API endpoint URL.
    pub fn base_url(&self) -> &Url {
        &self.inner.base
    }

    /// Configured XML protocol dialect.
    pub fn format(&self) -> FeedFormat {
        self.inner.format
    }

    /// Optional comma-separated category filter.
    pub fn categories(&self) -> Option<&str> {
        self.inner.categories.as_deref()
    }

    /// Shared polite pacer and circuit breaker for this feed instance.
    pub fn pacer(&self) -> &TrackerPacer {
        &self.inner.pacer
    }

    /// Queries `?t=caps` to verify credentials and read supported search parameters.
    pub async fn probe_caps(&self) -> Result<TorznabCaps, CoreError> {
        let xml = self.fetch_xml(&[("t", "caps")], "caps probe").await?;
        match parse_caps_document(&xml)? {
            ParsedCaps::Caps(caps) => {
                self.inner.pacer.record_success();
                Ok(caps)
            }
            ParsedCaps::ProtocolError(err) => Err(self.map_protocol_error(err, "caps probe")),
        }
    }

    /// Runs a health probe appropriate for the configured [`FeedFormat`]:
    /// `t=caps` for Torznab/Newznab endpoints, or a single feed read for plain RSS.
    pub async fn health_probe(&self) -> Result<String, CoreError> {
        if self.inner.format.supports_api_queries() {
            let caps = self.probe_caps().await?;
            let msg = match caps.server_title {
                Some(title) => {
                    let clean = scrub_secret(&title, self.inner.api_key.as_ref());
                    format!("Torznab caps probe succeeded ({clean}).")
                }
                None => "Torznab caps probe succeeded.".to_owned(),
            };
            Ok(msg)
        } else {
            let items = self.fetch_rss_feed().await?;
            Ok(format!("RSS feed reachable ({} item(s)).", items.len()))
        }
    }

    /// Queries `t=search&q=...` (with configured `cat=...` when present).
    pub async fn search_text(&self, query: &str) -> Result<Vec<RssFeedItem>, CoreError> {
        let mut params = vec![("t", "search".to_owned())];
        let trimmed = query.trim();
        if !trimmed.is_empty() {
            params.push(("q", trimmed.to_owned()));
        }
        self.append_categories(&mut params);
        self.fetch_owned_params(&params, "text search").await
    }

    /// Queries `t=movie&imdbid=...&q=...` (plus optional `tmdbid` and configured `cat`).
    pub async fn search_movie(
        &self,
        query: Option<&str>,
        imdb_id: Option<&str>,
        tmdb_id: Option<u32>,
    ) -> Result<Vec<RssFeedItem>, CoreError> {
        let mut params = vec![("t", "movie".to_owned())];
        if let Some(imdb) = imdb_id.map(str::trim).filter(|s| !s.is_empty()) {
            params.push(("imdbid", imdb.to_owned()));
        }
        if let Some(tmdb) = tmdb_id {
            params.push(("tmdbid", tmdb.to_string()));
        }
        if let Some(q) = query.map(str::trim).filter(|s| !s.is_empty()) {
            params.push(("q", q.to_owned()));
        }
        self.append_categories(&mut params);
        self.fetch_owned_params(&params, "movie search").await
    }

    /// Queries `t=tvsearch&q=...&season=...&ep=...` (plus optional `imdbid`, `tvdbid`, `cat`).
    pub async fn search_tv(
        &self,
        query: Option<&str>,
        season: Option<u32>,
        episode: Option<u32>,
        imdb_id: Option<&str>,
        tvdb_id: Option<u32>,
    ) -> Result<Vec<RssFeedItem>, CoreError> {
        let mut params = vec![("t", "tvsearch".to_owned())];
        if let Some(q) = query.map(str::trim).filter(|s| !s.is_empty()) {
            params.push(("q", q.to_owned()));
        }
        if let Some(s) = season {
            params.push(("season", s.to_string()));
        }
        if let Some(ep) = episode {
            params.push(("ep", ep.to_string()));
        }
        if let Some(imdb) = imdb_id.map(str::trim).filter(|s| !s.is_empty()) {
            params.push(("imdbid", imdb.to_owned()));
        }
        if let Some(tvdb) = tvdb_id {
            params.push(("tvdbid", tvdb.to_string()));
        }
        self.append_categories(&mut params);
        self.fetch_owned_params(&params, "TV search").await
    }

    /// Performs a single HTTP read of the RSS feed, returning parsed [`RssFeedItem`]s.
    ///
    /// For [`FeedFormat::Rss`], fetches the configured feed URL directly.
    /// For [`FeedFormat::Torznab`] and [`FeedFormat::Newznab`], issues `t=search`
    /// without a `q` parameter (with configured `cat=...` when present).
    pub async fn fetch_rss_feed(&self) -> Result<Vec<RssFeedItem>, CoreError> {
        if self.inner.format.supports_api_queries() {
            let mut params = vec![("t", "search".to_owned())];
            self.append_categories(&mut params);
            self.fetch_owned_params(&params, "RSS feed").await
        } else {
            self.fetch_feed_items(&[], "RSS feed").await
        }
    }

    fn append_categories(&self, params: &mut Vec<(&'static str, String)>) {
        if let Some(cats) = &self.inner.categories {
            params.push(("cat", cats.clone()));
        }
    }

    async fn fetch_owned_params(
        &self,
        owned: &[(&str, String)],
        what: &str,
    ) -> Result<Vec<RssFeedItem>, CoreError> {
        let borrowed: Vec<(&str, &str)> = owned.iter().map(|(k, v)| (*k, v.as_str())).collect();
        self.fetch_feed_items(&borrowed, what).await
    }

    async fn fetch_feed_items(
        &self,
        params: &[(&str, &str)],
        what: &str,
    ) -> Result<Vec<RssFeedItem>, CoreError> {
        let xml = self.fetch_xml(params, what).await?;
        match parse_feed_document(&xml, self.inner.format, Some(&self.inner.base))? {
            ParsedFeed::Items(items) => {
                self.inner.pacer.record_success();
                Ok(items)
            }
            ParsedFeed::ProtocolError(err) => Err(self.map_protocol_error(err, what)),
        }
    }

    async fn fetch_xml(&self, params: &[(&str, &str)], what: &str) -> Result<String, CoreError> {
        self.inner.pacer.acquire().await?;
        let url = self.build_request_url(params);
        let policy = FetchPolicy {
            allow_private_origin: self.inner.allow_private_origin.then_some(&self.inner.base),
            allow_cross_origin: true,
            api_key: self.inner.api_key.as_ref().map(Secret::expose),
            max_bytes: MAX_FEED_BYTES,
            content_types: &[],
        };
        let fetched = fetch_checked(url.as_str(), &policy)
            .await
            .map_err(|err| self.classify_fetch_error(what, err))?;
        String::from_utf8(fetched.bytes)
            .map_err(|_| CoreError::unavailable(format!("Torznab: {what} returned non-UTF-8 XML")))
    }

    fn build_request_url(&self, params: &[(&str, &str)]) -> Url {
        let mut url = self.inner.base.clone();
        let has_apikey = url
            .query_pairs()
            .any(|(k, _)| k.eq_ignore_ascii_case("apikey"));
        if !params.is_empty() || (!has_apikey && self.inner.api_key.is_some()) {
            let mut pairs = url.query_pairs_mut();
            for (k, v) in params {
                pairs.append_pair(k, v);
            }
            if !has_apikey {
                if let Some(key) = &self.inner.api_key {
                    pairs.append_pair("apikey", key.expose());
                }
            }
        }
        url
    }

    fn classify_fetch_error(&self, what: &str, err: CoreError) -> CoreError {
        if let Some(code) = err
            .message()
            .strip_prefix("the fetch answered HTTP ")
            .and_then(|raw| raw.trim().parse::<u16>().ok())
        {
            return match code {
                401 | 403 => CoreError::auth(format!(
                    "Torznab: credentials rejected during {what} (HTTP {code})"
                )),
                404 => CoreError::not_found(format!(
                    "Torznab: endpoint not found during {what} (HTTP 404)"
                )),
                429 => {
                    let wait = self.inner.pacer.record_trip(None);
                    CoreError::rate_limited(
                        wait,
                        format!("Torznab: rate limited during {what} (HTTP 429)"),
                    )
                }
                500..=599 => {
                    self.inner.pacer.record_trip(None);
                    CoreError::transient(format!(
                        "Torznab: upstream server error during {what} (HTTP {code})"
                    ))
                }
                _ => {
                    CoreError::unavailable(format!("Torznab: unexpected HTTP {code} during {what}"))
                }
            };
        }
        if matches!(err.class(), ErrorClass::Transient) {
            self.inner.pacer.record_trip(None);
            return CoreError::transient(format!(
                "Torznab: connection failure or timeout during {what}"
            ));
        }
        let clean = scrub_secret(err.message(), self.inner.api_key.as_ref());
        CoreError::new(err.class().clone(), format!("Torznab: {clean} ({what})"))
    }

    fn map_protocol_error(&self, err: TorznabXmlError, what: &str) -> CoreError {
        let code_label = err
            .code
            .map_or_else(|| "unknown".to_owned(), |c| c.to_string());
        if err.is_rate_limited() {
            let wait = self.inner.pacer.record_trip(None);
            CoreError::rate_limited(
                wait,
                format!("Torznab: indexer rate limit reached during {what} (code {code_label})"),
            )
        } else if err.is_auth() {
            CoreError::auth(format!(
                "Torznab: indexer rejected credentials during {what} (code {code_label})"
            ))
        } else if err.is_unsupported_function() {
            CoreError::invalid(format!(
                "Torznab: unsupported query parameter or function during {what} (code {code_label})"
            ))
        } else {
            CoreError::unavailable(format!(
                "Torznab: indexer returned protocol error during {what} (code {code_label})"
            ))
        }
    }
}

fn normalize_endpoint_url(raw: &str) -> Result<Url, CoreError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(CoreError::invalid(
            "Torznab: configured URL must not be empty",
        ));
    }
    let url = Url::parse(trimmed).map_err(|_| {
        CoreError::invalid("Torznab: configured URL is not a valid http or https URL")
    })?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err(CoreError::invalid(
            "Torznab: configured URL scheme must be http or https",
        ));
    }
    if url.host_str().is_none_or(str::is_empty) {
        return Err(CoreError::invalid(
            "Torznab: configured URL is missing a host",
        ));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(CoreError::invalid(
            "Torznab: configured URL must not embed credentials",
        ));
    }
    if url.fragment().is_some() {
        return Err(CoreError::invalid(
            "Torznab: configured URL must not contain a fragment",
        ));
    }
    Ok(url)
}

fn normalize_api_key(api_key: Option<Secret>) -> Result<Option<Secret>, CoreError> {
    let Some(secret) = api_key else {
        return Ok(None);
    };
    let trimmed = secret.expose().trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if trimmed.chars().any(char::is_control) {
        return Err(CoreError::invalid(
            "Torznab: API key contains invalid control characters",
        ));
    }
    Ok(Some(Secret::new(trimmed.to_owned())))
}

/// Removes any accidental occurrence of the secret value from a human-facing string.
pub(crate) fn scrub_secret(message: &str, api_key: Option<&Secret>) -> String {
    let Some(secret) = api_key.map(Secret::expose).filter(|s| !s.is_empty()) else {
        return message.to_owned();
    };
    if message.contains(secret) {
        message.replace(secret, "[REDACTED]")
    } else {
        message.to_owned()
    }
}
