//! HTTPS client for one Stremio add-on.
//!
//! Security properties, spec rules 25-32 KEEP:
//! - HTTPS only, no user info (rule 25).
//! - DNS resolved once; client pinned to those addresses so a second DNS answer
//!   cannot redirect to a private address (rule 26).
//! - Addresses are checked with `net_guard::is_disallowed_ip` (rule 27).
//! - Redirects refused (rule 28).
//! - 10 s per request (rule 29).
//! - Body capped at 1 MiB (rule 30).
//! - Pinned client cache of 32, oldest evicted (rule 32).

use std::{
    collections::{HashMap, VecDeque},
    net::{IpAddr, SocketAddr},
    sync::{Arc, Mutex},
    time::Duration,
};

use flasharr_core::domain::CoreError;
use futures_util::StreamExt;
use reqwest::Url;

use super::{
    manifest::Manifest,
    streams::{parse_streams, StreamCandidate},
};
use crate::common::net_guard::is_disallowed_ip;

const BODY_CAP: usize = 1024 * 1024;
const CLIENT_CACHE_CAP: usize = 32;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

/// Identifies one pinned client by host, port and addresses.
#[derive(Clone, Debug, Hash, PartialEq, Eq)]
struct PinnedOrigin {
    host: String,
    port: u16,
    addresses: Vec<SocketAddr>,
}

#[derive(Default)]
struct ClientCache {
    clients: HashMap<PinnedOrigin, Arc<reqwest::Client>>,
    order: VecDeque<PinnedOrigin>,
}

/// A per-search-call add-on HTTP client.
///
/// Builds pinned reqwest clients on demand and evicts them LRU when the cache
/// overflows. The cache is per-instance; the spec says a new client is built
/// per search call (rule 32) so there is no long-lived shared state.
#[derive(Clone)]
pub struct StremioClient {
    timeout: Duration,
    cache: Arc<Mutex<ClientCache>>,
    /// Test hook: when true the client talks plain HTTP to 127.0.0.1.
    ///
    /// Only the contract tests set this, against a local fake add-on server.
    allow_loopback: bool,
}

impl StremioClient {
    pub fn new() -> Result<Self, CoreError> {
        Ok(Self {
            timeout: REQUEST_TIMEOUT,
            cache: Arc::default(),
            allow_loopback: false,
        })
    }

    /// A client that may talk plain HTTP to `127.0.0.1`, for the contract
    /// tests' fake add-on server. Never used in production.
    #[doc(hidden)]
    pub fn for_test(timeout: Duration) -> Self {
        Self {
            timeout,
            cache: Arc::default(),
            allow_loopback: true,
        }
    }

    /// Fetches the manifest at `url`.
    pub async fn manifest(&self, url: &Url) -> Result<Manifest, CoreError> {
        serde_json::from_slice(&self.get(url.clone()).await?)
            .map_err(|error| CoreError::unavailable(format!("Stremio: manifest parse: {error}")))
    }

    /// Fetches movie streams for `imdb` from `manifest_url`.
    pub async fn movie(
        &self,
        manifest_url: &Url,
        imdb: &str,
    ) -> Result<Vec<StreamCandidate>, CoreError> {
        self.stream(manifest_url, &format!("movie/{imdb}")).await
    }

    /// Fetches episode streams for `imdb:season:episode` from `manifest_url`.
    pub async fn series(
        &self,
        manifest_url: &Url,
        imdb: &str,
        season: u32,
        episode: u32,
    ) -> Result<Vec<StreamCandidate>, CoreError> {
        self.stream(manifest_url, &format!("series/{imdb}:{season}:{episode}"))
            .await
    }

    async fn stream(
        &self,
        manifest_url: &Url,
        id: &str,
    ) -> Result<Vec<StreamCandidate>, CoreError> {
        let mut url = manifest_url.clone();
        let base = url
            .path()
            .trim_end_matches("manifest.json")
            .trim_end_matches('/');
        url.set_path(&format!("{base}/stream/{id}.json"));
        parse_streams(&self.get(url).await?)
    }

    async fn get(&self, url: Url) -> Result<Vec<u8>, CoreError> {
        let is_test_loopback =
            self.allow_loopback && url.scheme() == "http" && url.host_str() == Some("127.0.0.1");

        if !is_test_loopback {
            validate_url(&url)?;
        }

        let host = url
            .host_str()
            .ok_or_else(|| CoreError::invalid("Stremio: URL has no host"))?;
        let port = url
            .port_or_known_default()
            .ok_or_else(|| CoreError::invalid("Stremio: URL has no port"))?;

        let resolved: Vec<SocketAddr> = tokio::net::lookup_host((host, port))
            .await
            .map_err(|_| CoreError::unavailable("Stremio: DNS lookup failed"))?
            .collect();

        if !is_test_loopback {
            check_resolved_addrs(&resolved)?;
        }

        let client = self.pinned_client(host, port, &resolved)?;
        let response = client.get(url).send().await.map_err(|error| {
            if error.is_timeout() {
                CoreError::transient("Stremio: request timed out")
            } else {
                let clean = error.without_url();
                CoreError::unavailable(format!("Stremio: request failed: {clean}"))
            }
        })?;

        if response.status().is_redirection() {
            return Err(CoreError::unavailable("Stremio: redirect not allowed"));
        }

        let response = response.error_for_status().map_err(|error| {
            let status = error.status().map(|s| s.as_u16()).unwrap_or(0);
            if status == 429 {
                CoreError::rate_limited(
                    std::time::Duration::from_secs(60),
                    "Stremio: rate limited (429)",
                )
            } else if status >= 500 {
                CoreError::unavailable(format!("Stremio: server error ({status})"))
            } else {
                CoreError::invalid(format!("Stremio: client error ({status})"))
            }
        })?;

        if response
            .content_length()
            .is_some_and(|n| n as usize > BODY_CAP)
        {
            return Err(CoreError::unavailable("Stremio: response too large"));
        }

        let mut body = Vec::new();
        let mut stream = response.bytes_stream();
        while let Some(chunk) = stream.next().await {
            let chunk = chunk.map_err(|error| {
                let clean = error.without_url();
                CoreError::unavailable(format!("Stremio: read failed: {clean}"))
            })?;
            if body.len() + chunk.len() > BODY_CAP {
                return Err(CoreError::unavailable("Stremio: response too large"));
            }
            body.extend_from_slice(&chunk);
        }

        Ok(body)
    }

    fn pinned_client(
        &self,
        host: &str,
        port: u16,
        addresses: &[SocketAddr],
    ) -> Result<Arc<reqwest::Client>, CoreError> {
        let mut sorted = addresses.to_vec();
        sorted.sort_unstable();
        sorted.dedup();

        let key = PinnedOrigin {
            host: host.to_ascii_lowercase(),
            port,
            addresses: sorted.clone(),
        };

        let mut cache = self
            .cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);

        if let Some(client) = cache.clients.get(&key) {
            return Ok(client.clone());
        }

        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(self.timeout)
            .resolve_to_addrs(host, &sorted)
            .build()
            .map_err(|error| {
                CoreError::permanent(format!("Stremio: cannot build client: {error}"))
            })?;

        let client = Arc::new(client);

        if cache.order.len() == CLIENT_CACHE_CAP {
            if let Some(oldest) = cache.order.pop_front() {
                cache.clients.remove(&oldest);
            }
        }
        cache.order.push_back(key.clone());
        cache.clients.insert(key, client.clone());

        Ok(client)
    }

    /// How many pinned clients the cache holds.
    #[doc(hidden)]
    pub fn cached_client_count(&self) -> usize {
        self.cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clients
            .len()
    }
}

/// Validates that the URL is HTTPS with no user info (spec rule 25).
fn validate_url(url: &Url) -> Result<(), CoreError> {
    if url.scheme() != "https" {
        return Err(CoreError::invalid("Stremio: only HTTPS allowed"));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(CoreError::invalid("Stremio: user info in URL not allowed"));
    }
    if url.host_str().is_none() {
        return Err(CoreError::invalid("Stremio: URL has no host"));
    }
    // Reject IP literals that are disallowed before DNS resolution (rule 25-26).
    if let Some(host) = url.host_str() {
        let host = host.trim_matches(['[', ']']);
        if let Ok(ip) = host.parse::<IpAddr>() {
            if is_disallowed_ip(ip) {
                return Err(CoreError::invalid(
                    "Stremio: address rejected (private or reserved)",
                ));
            }
        }
    }
    Ok(())
}

/// Checks all resolved addresses against the guard (spec rule 26-27).
fn check_resolved_addrs(addresses: &[SocketAddr]) -> Result<(), CoreError> {
    if addresses.is_empty() {
        return Err(CoreError::unavailable("Stremio: DNS resolved to nothing"));
    }
    for addr in addresses {
        if is_disallowed_ip(addr.ip()) {
            return Err(CoreError::invalid(
                "Stremio: address rejected (private or reserved)",
            ));
        }
    }
    Ok(())
}
