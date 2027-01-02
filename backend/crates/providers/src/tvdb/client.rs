//! One method per TVDB endpoint, with the bearer token and the response cache.
//!
//! TVDB v4 wants a `POST /login` with the key and then a `Bearer` token on
//! every later call. The token lives in the client, is never logged, and is
//! renewed when a call answers 401 (the legacy code kept one token for the
//! process and never renewed it, `tvdb_service.rs:60-90`).
//!
//! Every GET goes through the cache, exactly as in the TMDB client: a key of
//! provider, kind of call and arguments, an expiry per kind, and failures are
//! never cached.

use std::{sync::Arc, time::Duration};

use flasharr_core::{
    domain::{time::Timestamp, CoreError},
    ports::{MetadataCache, Secret},
};
use reqwest::{Client, StatusCode, Url};
use serde::de::DeserializeOwned;
use tokio::sync::Mutex;

use super::{
    models::{Envelope, EpisodePage, LoginData, Paged, SearchPage, SeriesRecord},
    PROVIDER,
};
use crate::common::http::{build_client, transport_error, HttpProfile, RedirectRule};

/// The TVDB v4 API root.
pub const API_BASE: &str = "https://api4.thetvdb.com/v4/";
/// A TVDB request has this long overall (legacy: 8 s, `tvdb_service.rs:52`).
pub const TIMEOUT: Duration = Duration::from_secs(8);
/// Connecting to TVDB has this long.
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

/// How long each kind of answer is kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CacheKind {
    /// Details of one series, with its aliases: a day.
    Details,
    /// The episode list of one season: an hour.
    Episodes,
    /// A title search: ten minutes.
    Search,
}

impl CacheKind {
    /// The part of the cache key that names the kind.
    pub fn key(self) -> &'static str {
        match self {
            Self::Details => "details",
            Self::Episodes => "episodes",
            Self::Search => "search",
        }
    }

    /// How long a fresh answer is kept.
    pub fn ttl(self) -> Duration {
        match self {
            Self::Details => Duration::from_secs(24 * 60 * 60),
            Self::Episodes => Duration::from_secs(60 * 60),
            Self::Search => Duration::from_secs(10 * 60),
        }
    }
}

/// The endpoint root, the key, the token and the cache.
pub struct TvdbClient {
    base: Url,
    api_key: Secret,
    http: Client,
    cache: Arc<dyn MetadataCache>,
    /// The bearer token, renewed when a call answers 401.
    token: Mutex<Option<String>>,
}

impl TvdbClient {
    /// No network I/O: the client is built, not used.
    pub fn new(
        base: Url,
        api_key: Secret,
        cache: Arc<dyn MetadataCache>,
    ) -> Result<Self, CoreError> {
        let profile = HttpProfile {
            name: "tvdb",
            timeout: TIMEOUT,
            connect_timeout: CONNECT_TIMEOUT,
            user_agent: "flasharr",
            redirects: RedirectRule::Never,
        };
        Ok(Self {
            base,
            api_key,
            http: build_client(&profile)?,
            cache,
            token: Mutex::new(None),
        })
    }

    /// `POST /login`, keeping the token.
    pub async fn login(&self) -> Result<String, CoreError> {
        let url = self.url("/login")?;
        let response = self
            .http
            .post(url)
            .json(&serde_json::json!({ "apikey": self.api_key.expose() }))
            .send()
            .await
            .map_err(|error| transport_error(PROVIDER, "login", &error))?;
        let status = response.status();
        if status == StatusCode::UNAUTHORIZED || status == StatusCode::FORBIDDEN {
            return Err(CoreError::auth(format!("{PROVIDER} refused the API key")));
        }
        if !status.is_success() {
            return Err(CoreError::unavailable(format!(
                "{PROVIDER}: login answered HTTP {}",
                status.as_u16()
            )));
        }
        let body = response
            .text()
            .await
            .map_err(|error| transport_error(PROVIDER, "login", &error))?;
        let envelope: Envelope<LoginData> = serde_json::from_str(&body)
            .map_err(|_| CoreError::unavailable(format!("{PROVIDER} sent an unreadable login")))?;
        let token = envelope
            .data
            .map(|data| data.token)
            .filter(|token| !token.trim().is_empty())
            .ok_or_else(|| CoreError::auth(format!("{PROVIDER} refused the API key")))?;
        *self.token.lock().await = Some(token.clone());
        Ok(token)
    }

    /// `GET /series/{id}/extended`: the record with its aliases and seasons.
    pub async fn series(&self, id: u64) -> Result<SeriesRecord, CoreError> {
        let envelope: Envelope<SeriesRecord> = self
            .get(
                &format!("/series/{id}/extended"),
                &[("meta", "translations")],
                CacheKind::Details,
            )
            .await?;
        envelope
            .data
            .ok_or_else(|| CoreError::not_found(format!("{PROVIDER} has no such series")))
    }

    /// `GET /series/{id}/episodes/default?season={season}` as one page.
    pub async fn episodes(&self, id: u64, season: u32) -> Result<EpisodePage, CoreError> {
        let season_str = season.to_string();
        let paged: Paged<EpisodePage> = self
            .get(
                &format!("/series/{id}/episodes/default"),
                &[("season", season_str.as_str())],
                CacheKind::Episodes,
            )
            .await?;
        Ok(paged.data.unwrap_or_default())
    }

    /// `GET /search?query=…&type=series`.
    pub async fn search(&self, query: &str) -> Result<SearchPage, CoreError> {
        let envelope: Envelope<SearchPage> = self
            .get(
                "/search",
                &[("query", query), ("type", "series")],
                CacheKind::Search,
            )
            .await?;
        Ok(envelope.data.unwrap_or_default())
    }

    /// GETs `path` and parses the JSON, through the cache.
    async fn get<T: DeserializeOwned>(
        &self,
        path: &str,
        params: &[(&str, &str)],
        kind: CacheKind,
    ) -> Result<T, CoreError> {
        let key = cache_key(path, params);
        if let Some(cached) = self.cache.get(&key).await? {
            if let Ok(value) = serde_json::from_str(&cached) {
                return Ok(value);
            }
        }
        let token = self.token().await?;
        let body = self.fetch(path, params, &token).await?;
        let value: T = serde_json::from_str(&body)
            .map_err(|_| CoreError::unavailable(format!("{PROVIDER} sent an unreadable answer")))?;
        if let Err(error) = self.cache.put(&key, &body, expiry(kind)).await {
            tracing::warn!(%error, "the TVDB response cache is unavailable; continuing");
        }
        Ok(value)
    }

    /// The token, logging in when there is none.
    async fn token(&self) -> Result<String, CoreError> {
        if let Some(token) = self.token.lock().await.clone() {
            return Ok(token);
        }
        self.login().await
    }

    /// The one place a request is sent, so the retry after a 401 happens here.
    async fn fetch(
        &self,
        path: &str,
        params: &[(&str, &str)],
        token: &str,
    ) -> Result<String, CoreError> {
        let (status, body) = self.send(path, params, token).await?;
        if status != StatusCode::UNAUTHORIZED {
            return self.read(status, body).await;
        }
        // The token went stale: log in once more and try again.
        let fresh = self.login().await?;
        let (status, body) = self.send(path, params, &fresh).await?;
        self.read(status, body).await
    }

    /// Sends one GET and reads the body.
    async fn send(
        &self,
        path: &str,
        params: &[(&str, &str)],
        token: &str,
    ) -> Result<(StatusCode, String), CoreError> {
        let mut url = self.url(path)?;
        {
            let mut pairs = url.query_pairs_mut();
            for (name, value) in params {
                pairs.append_pair(name, value);
            }
        }
        let response = self
            .http
            .get(url)
            .bearer_auth(token)
            .send()
            .await
            .map_err(|error| transport_error(PROVIDER, action(path), &error))?;
        let status = response.status();
        let body = response
            .text()
            .await
            .map_err(|error| transport_error(PROVIDER, action(path), &error))?;
        Ok((status, body))
    }

    /// Turns a status and a body into an answer or an error.
    async fn read(&self, status: StatusCode, body: String) -> Result<String, CoreError> {
        match status {
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => {
                Err(CoreError::auth(format!("{PROVIDER} refused the API key")))
            }
            StatusCode::NOT_FOUND => Err(CoreError::not_found(format!(
                "{PROVIDER} has no such series"
            ))),
            status if status.is_success() => Ok(body),
            status => Err(CoreError::unavailable(format!(
                "{PROVIDER} answered HTTP {}",
                status.as_u16()
            ))),
        }
    }

    fn url(&self, path: &str) -> Result<Url, CoreError> {
        self.base
            .join(path.trim_start_matches('/'))
            .map_err(|_| CoreError::permanent("invalid built-in TVDB URL"))
    }
}

/// The cache key of one call: provider, kind of call and its arguments.
fn cache_key(path: &str, params: &[(&str, &str)]) -> String {
    let mut sorted: Vec<&(&str, &str)> = params.iter().collect();
    sorted.sort_by(|a, b| a.0.cmp(b.0));
    let arguments = sorted
        .iter()
        .map(|(name, value)| format!("{name}={value}"))
        .collect::<Vec<_>>()
        .join("&");
    format!("{PROVIDER}:{path}?{arguments}")
}

fn expiry(kind: CacheKind) -> Timestamp {
    Timestamp(millis_now() + kind.ttl().as_millis() as i64)
}

fn millis_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|since| since.as_millis() as i64)
        .unwrap_or(0)
}

fn action(path: &str) -> &'static str {
    if path.starts_with("/search") {
        "title search"
    } else if path.contains("/episodes") {
        "episode list"
    } else {
        "details"
    }
}

#[cfg(test)]
mod url_tests {
    use super::*;
    use reqwest::Url;

    #[test]
    fn base_join_preserves_version_segment() {
        let base = Url::parse(API_BASE).unwrap();
        assert_eq!(
            base.join("series/123").unwrap().as_str(),
            "https://api4.thetvdb.com/v4/series/123"
        );
    }

    #[test]
    fn base_join_preserves_version_for_login() {
        let base = Url::parse(API_BASE).unwrap();
        assert_eq!(
            base.join("login").unwrap().as_str(),
            "https://api4.thetvdb.com/v4/login"
        );
    }
}
