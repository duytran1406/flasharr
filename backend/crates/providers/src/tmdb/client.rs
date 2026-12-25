//! One method per TMDB endpoint, with the response cache.
//!
//! Every GET goes through [`TmdbClient::get`], which:
//!
//! - asks the [`MetadataCache`] first, by a key of provider, kind and arguments,
//!   and re-parses the stored JSON when it has not expired;
//! - sends `api_key` as a query parameter (legacy v3 shape) and never logs it
//!   or any URL, because the URL carries the key;
//! - writes a successful answer to the cache with the expiry the caller chose
//!   for that kind of call. Failures are never cached (`specs/search.md` rule 15).
//!
//! One instance of the plugin has one client, so one key. Rebuilds make a new
//! client and a new cache namespace only when the key changed: the key is not
//! part of the cache key, because a response does not depend on the key.

use std::{sync::Arc, time::Duration};

use flasharr_core::{
    domain::{time::Timestamp, CoreError},
    ports::{MetadataCache, Secret},
};
use reqwest::{Client, StatusCode, Url};
use serde::de::DeserializeOwned;

use super::{
    models::{
        Collection, FindResults, MovieDetails, MovieSummary, Page, SeasonDetails, SeriesDetails,
        SeriesSummary, TmdbEpisodeCreditsResponse, TmdbMovieCreditsResponse,
        TmdbSeasonAggregateCreditsResponse, Videos,
    },
    PROVIDER,
};
use crate::common::http::{build_client, transport_error, HttpProfile, RedirectRule};

/// The TMDB v3 API root.
pub const API_BASE: &str = "https://api.themoviedb.org/3/";
/// A TMDB request has this long overall (legacy: 8 s, `tmdb_service.rs:91`).
pub const TIMEOUT: Duration = Duration::from_secs(8);
/// Connecting to TMDB has this long.
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

/// How long each kind of answer is kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CacheKind {
    /// Details of one title, aliases and ids: a day.
    Details,
    /// A `/find` id mapping: a week (ids never change).
    Find,
    /// A title search: ten minutes.
    Search,
    /// A discover or trending page: an hour.
    List,
}

impl CacheKind {
    /// The part of the cache key that names the kind.
    pub fn key(self) -> &'static str {
        match self {
            Self::Details => "details",
            Self::Find => "find",
            Self::Search => "search",
            Self::List => "list",
        }
    }

    /// How long a fresh answer is kept.
    pub fn ttl(self) -> Duration {
        match self {
            Self::Details => Duration::from_secs(24 * 60 * 60),
            Self::Find => Duration::from_secs(7 * 24 * 60 * 60),
            Self::Search => Duration::from_secs(10 * 60),
            Self::List => Duration::from_secs(60 * 60),
        }
    }
}

/// The endpoint root and the cache. Tests point the root at a local server.
pub struct TmdbClient {
    base: Url,
    api_key: Secret,
    http: Client,
    cache: Arc<dyn MetadataCache>,
}

impl TmdbClient {
    /// No network I/O: the client is built, not used.
    pub fn new(
        base: Url,
        api_key: Secret,
        cache: Arc<dyn MetadataCache>,
    ) -> Result<Self, CoreError> {
        let profile = HttpProfile {
            name: "tmdb",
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
        })
    }

    /// `/movie/{id}` with alternative titles, translations, external ids,
    /// keywords, release dates and watch providers.
    pub async fn movie_details(&self, id: u32) -> Result<MovieDetails, CoreError> {
        self.get_json(
            &format!("/movie/{id}"),
            &[(
                "append_to_response",
                "alternative_titles,translations,external_ids,keywords,release_dates,watch/providers",
            )],
            CacheKind::Details,
        )
        .await
    }

    /// `/tv/{id}` with alternative titles, translations, external ids, keywords,
    /// content ratings and watch providers.
    pub async fn series_details(&self, id: u32) -> Result<SeriesDetails, CoreError> {
        self.get_json(
            &format!("/tv/{id}"),
            &[(
                "append_to_response",
                "alternative_titles,translations,external_ids,keywords,content_ratings,watch/providers",
            )],
            CacheKind::Details,
        )
        .await
    }

    /// `/tv/{id}/season/{season}`: one season and its episodes.
    pub async fn season_details(&self, id: u32, season: u32) -> Result<SeasonDetails, CoreError> {
        self.get_json(
            &format!("/tv/{id}/season/{season}"),
            &[],
            CacheKind::Details,
        )
        .await
    }

    /// `/movie/{id}/credits`: cast credits for a movie.
    pub async fn movie_credits(&self, id: u32) -> Result<TmdbMovieCreditsResponse, CoreError> {
        self.get_json(&format!("/movie/{id}/credits"), &[], CacheKind::Details)
            .await
    }

    /// `/tv/{id}/season/{season}/aggregate_credits`: aggregate cast credits for a season.
    pub async fn season_aggregate_credits(
        &self,
        id: u32,
        season: u32,
    ) -> Result<TmdbSeasonAggregateCreditsResponse, CoreError> {
        self.get_json(
            &format!("/tv/{id}/season/{season}/aggregate_credits"),
            &[],
            CacheKind::Details,
        )
        .await
    }

    /// `/tv/{id}/season/{season}/episode/{episode}/credits`: cast and guest stars for an episode.
    pub async fn episode_credits(
        &self,
        id: u32,
        season: u32,
        episode: u32,
    ) -> Result<TmdbEpisodeCreditsResponse, CoreError> {
        self.get_json(
            &format!("/tv/{id}/season/{season}/episode/{episode}/credits"),
            &[],
            CacheKind::Details,
        )
        .await
    }

    /// `/movie/{id}/videos`: trailers and teasers for a movie (ADR 0020 P0.6).
    pub async fn movie_videos(&self, id: u32) -> Result<Videos, CoreError> {
        self.get_json(&format!("/movie/{id}/videos"), &[], CacheKind::Details)
            .await
    }

    /// `/tv/{id}/videos`: trailers and teasers for a series (ADR 0020 P0.6).
    pub async fn series_videos(&self, id: u32) -> Result<Videos, CoreError> {
        self.get_json(&format!("/tv/{id}/videos"), &[], CacheKind::Details)
            .await
    }

    /// `/find/{id}` for one external source (`imdb_id` or `tvdb_id`).
    pub async fn find(&self, id: &str, source: &str) -> Result<FindResults, CoreError> {
        self.get_json(
            &format!("/find/{id}"),
            &[("external_source", source)],
            CacheKind::Find,
        )
        .await
    }

    /// `/search/movie?query=…`, page 1.
    pub async fn search_movie(&self, query: &str) -> Result<Page<MovieSummary>, CoreError> {
        self.get_json("/search/movie", &[("query", query)], CacheKind::Search)
            .await
    }

    /// `/search/tv?query=…`, page 1.
    pub async fn search_series(&self, query: &str) -> Result<Page<SeriesSummary>, CoreError> {
        self.get_json("/search/tv", &[("query", query)], CacheKind::Search)
            .await
    }

    /// `/trending/{movie|tv}/{window}` as a movie page.
    pub async fn trending_movies(&self, window: &str) -> Result<Page<MovieSummary>, CoreError> {
        self.get_json_pairs(&format!("/trending/movie/{window}"), &[], CacheKind::List)
            .await
    }

    /// `/trending/{movie|tv}/{window}` as a series page.
    pub async fn trending_series(&self, window: &str) -> Result<Page<SeriesSummary>, CoreError> {
        self.get_json_pairs(&format!("/trending/tv/{window}"), &[], CacheKind::List)
            .await
    }

    /// `/discover/movie` with the query string already built.
    pub async fn discover_movies(
        &self,
        query: &[(String, String)],
    ) -> Result<Page<MovieSummary>, CoreError> {
        self.get_json_pairs("/discover/movie", query, CacheKind::List)
            .await
    }

    /// `/discover/tv` with the query string already built.
    pub async fn discover_series(
        &self,
        query: &[(String, String)],
    ) -> Result<Page<SeriesSummary>, CoreError> {
        self.get_json_pairs("/discover/tv", query, CacheKind::List)
            .await
    }

    /// `/movie/{id}/similar`, page 1. TMDB has no series equivalent Flasharr uses.
    pub async fn similar_movies(&self, id: u32) -> Result<Page<MovieSummary>, CoreError> {
        self.get_json_pairs(&format!("/movie/{id}/similar"), &[], CacheKind::List)
            .await
    }

    /// `/movie/{id}/recommendations`, page 1.
    pub async fn recommended_movies(&self, id: u32) -> Result<Page<MovieSummary>, CoreError> {
        self.get_json_pairs(
            &format!("/movie/{id}/recommendations"),
            &[],
            CacheKind::List,
        )
        .await
    }

    /// `/tv/{id}/similar`, page 1.
    pub async fn similar_series(&self, id: u32) -> Result<Page<SeriesSummary>, CoreError> {
        self.get_json_pairs(&format!("/tv/{id}/similar"), &[], CacheKind::List)
            .await
    }

    /// `/tv/{id}/recommendations`, page 1.
    pub async fn recommended_series(&self, id: u32) -> Result<Page<SeriesSummary>, CoreError> {
        self.get_json_pairs(&format!("/tv/{id}/recommendations"), &[], CacheKind::List)
            .await
    }

    /// `/collection/{id}`: the parts of a collection and its heading.
    pub async fn collection(&self, id: u32) -> Result<Collection, CoreError> {
        self.get_json(&format!("/collection/{id}"), &[], CacheKind::Details)
            .await
    }

    /// GETs `path` and parses the JSON, through the cache.
    async fn get_json<T: DeserializeOwned>(
        &self,
        path: &str,
        params: &[(&str, &str)],
        kind: CacheKind,
    ) -> Result<T, CoreError> {
        let pairs: Vec<(String, String)> = params
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect();
        self.get_json_pairs(path, &pairs, kind).await
    }

    /// GETs `path` with owned pairs, through the cache.
    async fn get_json_pairs<T: DeserializeOwned>(
        &self,
        path: &str,
        params: &[(String, String)],
        kind: CacheKind,
    ) -> Result<T, CoreError> {
        let key = cache_key(path, params);
        if let Some(cached) = self.cache.get(&key).await? {
            if let Ok(value) = serde_json::from_str(&cached) {
                return Ok(value);
            }
        }
        let mut url = self
            .base
            .join(path.trim_start_matches('/'))
            .map_err(|_| invalid_url())?;
        {
            let mut pairs = url.query_pairs_mut();
            pairs.append_pair("api_key", self.api_key.expose());
            for (name, value) in params {
                pairs.append_pair(name, value);
            }
        }
        let response = self
            .http
            .get(url)
            .send()
            .await
            .map_err(|error| transport_error(PROVIDER, action(path), &error))?;
        let status = response.status();
        if status == StatusCode::UNAUTHORIZED {
            return Err(CoreError::auth(format!("{PROVIDER} refused the API key")));
        }
        if status == StatusCode::NOT_FOUND {
            return Err(CoreError::not_found(format!(
                "{PROVIDER} has no {}",
                thing(path)
            )));
        }
        if !status.is_success() {
            return Err(CoreError::unavailable(format!(
                "{PROVIDER}: {} answered HTTP {}",
                thing(path),
                status.as_u16()
            )));
        }
        let body = response
            .text()
            .await
            .map_err(|error| transport_error(PROVIDER, action(path), &error))?;
        let value: T =
            serde_json::from_str(&body).map_err(|_| CoreError::unavailable(unreadable(path)))?;
        if let Err(error) = self.cache.put(&key, &body, expiry(kind)).await {
            tracing::warn!(%error, "the TMDB response cache is unavailable; continuing");
        }
        Ok(value)
    }
}

/// The cache key of one call: provider, kind of call and its arguments.
fn cache_key(path: &str, params: &[(String, String)]) -> String {
    let mut sorted: Vec<&(String, String)> = params.iter().collect();
    sorted.sort_by(|a, b| a.0.cmp(&b.0));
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
    if path.starts_with("/find") {
        "id lookup"
    } else if path.starts_with("/search") {
        "title search"
    } else if path.starts_with("/discover")
        || path.starts_with("/trending")
        || path.contains("/similar")
        || path.contains("/recommendations")
    {
        "list"
    } else {
        "details"
    }
}

fn thing(path: &str) -> &'static str {
    if path.contains("/tv/") || path.starts_with("/tv") {
        "such series"
    } else {
        "such title"
    }
}

fn invalid_url() -> CoreError {
    CoreError::permanent("invalid built-in TMDB URL")
}

fn unreadable(path: &str) -> String {
    format!("{PROVIDER} sent an unreadable answer for {path}")
}

#[cfg(test)]
mod url_tests {
    use super::*;
    use reqwest::Url;

    #[test]
    fn base_join_preserves_version_segment() {
        let base = Url::parse(API_BASE).unwrap();
        assert_eq!(
            base.join("movie/550").unwrap().as_str(),
            "https://api.themoviedb.org/3/movie/550"
        );
    }

    #[test]
    fn base_join_preserves_version_for_discover() {
        let base = Url::parse(API_BASE).unwrap();
        assert_eq!(
            base.join("discover/movie").unwrap().as_str(),
            "https://api.themoviedb.org/3/discover/movie"
        );
    }

    #[test]
    fn base_join_preserves_version_for_trending() {
        let base = Url::parse(API_BASE).unwrap();
        assert_eq!(
            base.join("trending/movie/day").unwrap().as_str(),
            "https://api.themoviedb.org/3/trending/movie/day"
        );
    }

    #[test]
    fn season_path_preserves_version_segment() {
        let base = Url::parse(API_BASE).unwrap();
        assert_eq!(
            base.join("tv/550/season/1").unwrap().as_str(),
            "https://api.themoviedb.org/3/tv/550/season/1"
        );
    }

    #[test]
    fn season_path_with_two_digit_number_preserves_version_segment() {
        let base = Url::parse(API_BASE).unwrap();
        assert_eq!(
            base.join("tv/1399/season/12").unwrap().as_str(),
            "https://api.themoviedb.org/3/tv/1399/season/12"
        );
    }
}

#[cfg(test)]
mod client_tests {
    use super::*;
    use axum::{extract::Query, routing::get, Router};
    use serde_json::Value;
    use tokio::net::TcpListener;

    use crate::tmdb::no_cache::NoCache;

    const SEASON_1399_1: &str = include_str!("../../tests/fixtures/tmdb/season_1399_1.json");

    /// The detail calls append the new blocks, and `season_details` parses the
    /// fixture with every episode field (ADR 0016 test plan 3).
    #[tokio::test]
    async fn details_append_new_blocks_and_season_parses_fixture() {
        let app = Router::new()
            .route(
                "/movie/:id",
                get(|Query(params): Query<Value>| async move {
                    assert_eq!(
                        params["append_to_response"],
                        "alternative_titles,translations,external_ids,keywords,release_dates,watch/providers"
                    );
                    r#"{"id":550,"title":"Fight Club"}"#
                }),
            )
            .route(
                "/tv/:id",
                get(|Query(params): Query<Value>| async move {
                    assert_eq!(
                        params["append_to_response"],
                        "alternative_titles,translations,external_ids,keywords,content_ratings,watch/providers"
                    );
                    r#"{"id":1399,"name":"Game of Thrones"}"#
                }),
            )
            .route(
                "/tv/:id/season/:season",
                get(
                    |axum::extract::Path((id, season)): axum::extract::Path<(u32, u32)>| async move {
                        assert_eq!((id, season), (1399, 1));
                        SEASON_1399_1
                    },
                ),
            );
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });
        let client = TmdbClient::new(
            Url::parse(&format!("http://{addr}")).unwrap(),
            Secret::new("test-key"),
            Arc::new(NoCache),
        )
        .unwrap();

        client.movie_details(550).await.unwrap();
        client.series_details(1399).await.unwrap();
        let season = client.season_details(1399, 1).await.unwrap();
        assert_eq!(season.id, 3624);
        assert_eq!(season.name.as_deref(), Some("Season 1"));
        assert_eq!(season.season_number, 1);
        assert_eq!(season.episodes.len(), 2);
        let first = &season.episodes[0];
        assert_eq!(first.id, Some(63056));
        assert_eq!(first.name.as_deref(), Some("Winter Is Coming"));
        assert_eq!(
            first.overview.as_deref(),
            Some("Lord Eddard Stark is troubled by the arrival of King Robert Baratheon.")
        );
        assert_eq!(
            first.still_path.as_deref(),
            Some("/x7kdJwPjMlYKjFqZlVYlVYlVYlV.jpg")
        );
        assert_eq!(first.air_date.as_deref(), Some("2011-04-17"));
        assert_eq!(first.episode_number, 1);
        assert_eq!(first.season_number, 1);
        assert_eq!(first.vote_average, Some(7.8));
        let second = &season.episodes[1];
        assert_eq!(second.still_path, None, "a null still reads as not known");
        assert_eq!(second.overview.as_deref(), Some(""));
    }
}
