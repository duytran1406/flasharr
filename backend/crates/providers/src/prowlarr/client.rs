//! One method per Prowlarr endpoint (`specs/torrent-debrid.md` section 3).
//!
//! The API key is sent as the `X-Api-Key` header, never in a url (P4). The
//! client never follows a redirect itself: indexers that redirect answers go
//! through the fetch wrapper of [`crate::common::net_guard`] when a
//! `.torrent` is fetched, and a redirected search result is simply an error.

use std::{sync::Arc, time::Duration};

use flasharr_core::{domain::CoreError, ports::Secret};
use reqwest::{Client, StatusCode, Url};

use super::{errors, models::Indexer};
use crate::common::http::{build_client, transport_error, HttpProfile, RedirectRule};

/// The Prowlarr base url (`http://host:9696`).
pub type Base = Url;

/// The base url Prowlarr documents as the default (P1).
pub const DEFAULT_BASE: &str = "http://localhost:9696";

/// Search and indexer list calls. Prowlarr waits for all its enabled indexers
/// before answering; a single slow indexer can hold a search for minutes
/// (staging: the same aggregate took 9.9 s from one host and >140 s from
/// another). The timeout bounds a dead connection only — per the user's
/// direction, a slow-but-working indexer must still contribute results.
pub const API_TIMEOUT: Duration = Duration::from_secs(300);
/// Connecting: 10 s.
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

/// A search response body is capped at 4 MiB and must be UTF-8 (P5).
pub const MAX_RESPONSE_BYTES: usize = 4 * 1024 * 1024;

/// Results asked of one request.
pub const DEFAULT_LIMIT: usize = 100;

const USER_AGENT: &str = concat!("Flasharr/", env!("CARGO_PKG_VERSION"));

/// One Prowlarr search request: what is being looked for and where.
#[derive(Debug, Clone)]
pub struct SearchRequest {
    pub query: String,
    /// `movie`, `tvsearch` or `search`.
    pub search_type: String,
    pub limit: usize,
    /// Comma-separated category numbers, when configured (P1).
    pub categories: Option<String>,
    /// External ids, sent only when the request shape carries them (P2).
    pub tmdb_id: Option<String>,
    pub imdb_id: Option<String>,
    pub tvdb_id: Option<String>,
    pub season: Option<u32>,
    pub episode: Option<u32>,
}

/// The HTTP client of one Prowlarr instance. Clones share one connection pool.
#[derive(Clone)]
pub struct ProwlarrClient {
    inner: Arc<Inner>,
}

struct Inner {
    base: Url,
    api_key: Secret,
    client: Client,
}

impl ProwlarrClient {
    /// Builds the client. No network I/O.
    pub fn new(base: &str, api_key: Secret) -> Result<Self, CoreError> {
        let base = normalize_base(base)?;
        let profile = HttpProfile {
            name: "prowlarr",
            timeout: API_TIMEOUT,
            connect_timeout: CONNECT_TIMEOUT,
            user_agent: USER_AGENT,
            redirects: RedirectRule::Never,
        };
        Ok(Self {
            inner: Arc::new(Inner {
                base,
                api_key,
                client: build_client(&profile)?,
            }),
        })
    }

    /// The base url, for the net guard's private-origin exception.
    pub fn base(&self) -> &Url {
        &self.inner.base
    }

    /// The API key, for the fetch wrapper's header. Never log it.
    pub fn api_key(&self) -> &Secret {
        &self.inner.api_key
    }

    /// `GET /api/v1/indexer`, keeping only enabled torrent indexers (P3).
    pub async fn indexers(&self) -> Result<Vec<Indexer>, CoreError> {
        let url = self.url("/api/v1/indexer")?;
        let response = self.send(url).await?;
        let body = errors::read_body(response, MAX_RESPONSE_BYTES).await?;
        let all: Vec<Indexer> =
            serde_json::from_str(&body).map_err(|_| errors::bad_body("the indexer list"))?;
        Ok(all
            .into_iter()
            .filter(Indexer::is_enabled_torrent)
            .collect())
    }

    /// `GET /api/v1/search` with the request's parameters (P2). The body is
    /// returned raw: it is JSON from Prowlarr's own endpoints, or Torznab
    /// XML from an indexer that was proxied, and the caller parses both (P6).
    pub async fn search(&self, request: &SearchRequest) -> Result<String, CoreError> {
        let mut url = self.url("/api/v1/search")?;
        {
            let mut pairs = url.query_pairs_mut();
            pairs.append_pair("query", &request.query);
            pairs.append_pair("type", &request.search_type);
            pairs.append_pair("limit", &request.limit.to_string());
            if let Some(categories) = request
                .categories
                .as_deref()
                .filter(|c| !c.trim().is_empty())
            {
                pairs.append_pair("categories", categories.trim());
            }
            if let Some(value) = request.tmdb_id.as_deref() {
                pairs.append_pair("tmdbId", value);
            }
            if let Some(value) = request.imdb_id.as_deref() {
                pairs.append_pair("imdbId", value);
            }
            if let Some(value) = request.tvdb_id.as_deref() {
                pairs.append_pair("tvdbId", value);
            }
            if let Some(value) = request.season {
                pairs.append_pair("season", &value.to_string());
            }
            if let Some(value) = request.episode {
                pairs.append_pair("episode", &value.to_string());
            }
        }
        let response = self.send(url).await?;
        errors::read_body(response, MAX_RESPONSE_BYTES).await
    }

    /// The one status endpoint, for the health check.
    pub async fn system_status(&self) -> Result<(), CoreError> {
        let url = self.url("/api/v1/system/status")?;
        self.send(url).await.map(|_| ())
    }

    async fn send(&self, url: Url) -> Result<reqwest::Response, CoreError> {
        let response = self
            .inner
            .client
            .get(url)
            .header("X-Api-Key", self.inner.api_key.expose())
            .send()
            .await
            .map_err(|error| transport_error(errors::PROVIDER, "the request", &error))?;
        match response.status() {
            StatusCode::OK => Ok(response),
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => Err(errors::auth()),
            StatusCode::TOO_MANY_REQUESTS => Err(errors::rate_limited()),
            status if status.is_server_error() => Err(errors::transient()),
            status => Err(errors::status(status)),
        }
    }

    fn url(&self, path: &str) -> Result<Url, CoreError> {
        self.inner.base.join(path).map_err(|_| errors::bad_base())
    }
}

/// Accepts `http://host:port`, `https://…`, with or without a trailing slash.
fn normalize_base(base: &str) -> Result<Url, CoreError> {
    let trimmed = base.trim().trim_end_matches('/');
    let url = Url::parse(trimmed).map_err(|_| errors::bad_base())?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err(errors::bad_base());
    }
    if url.host_str().is_none() {
        return Err(errors::bad_base());
    }
    Ok(url)
}

/// What a raw result url needs before it can be fetched (P12).
pub fn is_torrent_download_url(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    !lower.starts_with("magnet:")
        && (lower.contains("apikey=")
            || lower.contains("/download?")
            || lower.contains("download.php?id=")
            || lower.contains(".torrent"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base_urls_are_normalized() {
        for base in ["http://localhost:9696/", "http://prowlarr.test:9696"] {
            assert!(normalize_base(base).is_ok(), "{base}");
        }
        for base in ["magnet:?xt=x", "ftp://host", "http://", ""] {
            assert!(normalize_base(base).is_err(), "{base}");
        }
    }

    #[test]
    fn upload_style_urls_are_recognized() {
        for url in [
            "https://i.test/download?id=1",
            "https://i.test/download.php?id=1",
            "https://i.test/file.torrent",
            "https://i.test/f?apikey=K",
        ] {
            assert!(is_torrent_download_url(url), "{url}");
        }
        assert!(!is_torrent_download_url("magnet:?xt=urn:btih:x"));
        assert!(!is_torrent_download_url("https://i.test/details/1"));
    }
}
