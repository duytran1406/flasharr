//! `YTS` public movie tracker adapter (`PLUGIN = "yts"`, default `https://yts.mx`).
//!
//! Queries `/api/v2/list_movies.json?query_term=...` (preferring canonical IMDB ID
//! when `SearchQuery` carries one, otherwise falling back to movie title), and maps
//! each `movies[].torrents[]` entry into a descriptive release title
//! (`"{title} ({year}) {quality} {type} {codec}-YTS"`) + magnet `RawCandidate`.

use std::{
    collections::HashSet,
    time::{Duration, Instant},
};

use async_trait::async_trait;
use flasharr_core::{
    domain::{
        ids::SourceId,
        locator::{Locator, TorrentSource},
        media::{MediaKind, Target},
        CoreError, InfoHash, SensitiveUrl,
    },
    ports::{ProviderHealth, ProviderStatus, RawCandidate, SearchCaps, SearchQuery, SearchSource},
};
use serde::{Deserialize, Deserializer};

use super::{
    build_magnet, normalize_imdb_tt, parse_human_size, TrackerClient, MIN_REQUEST_INTERVAL,
};

/// Stable plugin identifier for YTS.
pub const PLUGIN: &str = "yts";

/// Human-readable display name for YTS.
pub const DISPLAY_NAME: &str = "YTS";

/// Default public YTS mirror URL.
pub const DEFAULT_BASE_URL: &str = "https://yts.mx";

/// Maximum movies requested per YTS v2 API call (YTS caps `limit` at 50).
pub const DEFAULT_LIMIT: usize = 50;

/// Built-in zero-Prowlarr `YTS` search source and health checker.
#[derive(Clone)]
pub struct YtsSource {
    id: SourceId,
    client: TrackerClient,
}

impl YtsSource {
    /// Creates a YTS adapter against `base_url` with polite request pacing.
    pub fn new(id: SourceId, base_url: &str, min_interval: Duration) -> Result<Self, CoreError> {
        let client = TrackerClient::new(DISPLAY_NAME, base_url, min_interval)?;
        Ok(Self { id, client })
    }

    /// Creates a YTS adapter with [`DEFAULT_BASE_URL`] and [`MIN_REQUEST_INTERVAL`].
    pub fn with_default_base(id: SourceId) -> Result<Self, CoreError> {
        Self::new(id, DEFAULT_BASE_URL, MIN_REQUEST_INTERVAL)
    }

    /// Wraps an already-constructed [`TrackerClient`].
    pub fn with_client(id: SourceId, client: TrackerClient) -> Self {
        Self { id, client }
    }

    /// Enforces public-IP-only DNS resolution even for the configured `base_url`.
    pub fn with_strict_public_only(mut self, strict: bool) -> Self {
        self.client = self.client.with_strict_public_only(strict);
        self
    }

    /// Returns the underlying [`TrackerClient`].
    pub fn client(&self) -> &TrackerClient {
        &self.client
    }
}

#[async_trait]
impl SearchSource for YtsSource {
    fn id(&self) -> SourceId {
        self.id.clone()
    }

    fn capabilities(&self) -> SearchCaps {
        SearchCaps {
            movies: true,
            episodes: false,
            season_packs: false,
            needs_external_ids: false,
        }
    }

    async fn search(&self, query: &SearchQuery) -> Result<Vec<RawCandidate>, CoreError> {
        if query.media.kind == MediaKind::Series || !matches!(query.target, Target::Movie) {
            return Ok(Vec::new());
        }
        let imdb_tt = query.media.ids.imdb.as_deref().and_then(normalize_imdb_tt);
        let Some(query_term) = select_query_term(query, imdb_tt.as_deref()) else {
            return Ok(Vec::new());
        };
        let mut url = self.client.endpoint_url("/api/v2/list_movies.json")?;
        url.query_pairs_mut()
            .append_pair("query_term", &query_term)
            .append_pair("limit", &DEFAULT_LIMIT.to_string());
        let body = self.client.get_text(&url).await?;
        parse_yts_response(&body, imdb_tt.as_deref())
    }
}

#[async_trait]
impl ProviderHealth for YtsSource {
    async fn check(&self) -> ProviderStatus {
        let started = Instant::now();
        let outcome = async {
            let mut url = self.client.endpoint_url("/api/v2/list_movies.json")?;
            url.query_pairs_mut().append_pair("limit", "1");
            let body = self.client.get_text(&url).await?;
            let _ = parse_yts_envelope(&body)?;
            Ok::<(), CoreError>(())
        }
        .await;
        let latency_ms = Some(started.elapsed().as_millis() as u64);
        match outcome {
            Ok(()) => ProviderStatus {
                healthy: true,
                message: "YTS v2 API answered the status check.".to_owned(),
                latency_ms,
            },
            Err(error) => ProviderStatus {
                healthy: false,
                message: error.message().to_owned(),
                latency_ms,
            },
        }
    }
}

fn select_query_term(query: &SearchQuery, imdb_tt: Option<&str>) -> Option<String> {
    if let Some(imdb) = imdb_tt {
        return Some(imdb.to_owned());
    }
    let primary = query.media.title.trim();
    if !primary.is_empty() {
        return Some(primary.to_owned());
    }
    query
        .aliases
        .iter()
        .map(|alias| alias.trim())
        .find(|alias| !alias.is_empty())
        .map(str::to_owned)
}

#[derive(Debug, Deserialize)]
struct YtsEnvelope {
    #[serde(default)]
    status: String,
    #[serde(default)]
    status_message: String,
    #[serde(default)]
    data: Option<YtsData>,
}

#[derive(Debug, Deserialize)]
struct YtsData {
    #[serde(default)]
    movies: Option<Vec<YtsMovie>>,
}

#[derive(Debug, Deserialize)]
struct YtsMovie {
    #[serde(default)]
    imdb_code: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    title_english: String,
    #[serde(default)]
    year: u16,
    #[serde(default)]
    torrents: Option<Vec<YtsTorrent>>,
}

#[derive(Debug, Deserialize)]
struct YtsTorrent {
    #[serde(default)]
    hash: String,
    #[serde(default)]
    quality: String,
    #[serde(rename = "type", default)]
    torrent_type: String,
    #[serde(default)]
    video_codec: String,
    #[serde(default)]
    size: String,
    #[serde(default, deserialize_with = "deserialize_opt_u64")]
    size_bytes: Option<u64>,
    #[serde(default, deserialize_with = "deserialize_opt_u32")]
    seeds: Option<u32>,
    #[serde(default, deserialize_with = "deserialize_opt_u32")]
    peers: Option<u32>,
}

fn parse_yts_envelope(body: &str) -> Result<YtsEnvelope, CoreError> {
    let envelope: YtsEnvelope = serde_json::from_str(body)
        .map_err(|_| CoreError::unavailable("YTS: response is not valid YTS v2 JSON"))?;
    if !envelope.status.eq_ignore_ascii_case("ok") {
        let detail = if envelope.status_message.trim().is_empty() {
            "API returned non-ok status"
        } else {
            envelope.status_message.trim()
        };
        return Err(CoreError::unavailable(format!("YTS: {detail}")));
    }
    Ok(envelope)
}

/// Parses a YTS v2 `list_movies.json` response body into [`RawCandidate`]s.
pub fn parse_yts_response(
    body: &str,
    expected_imdb: Option<&str>,
) -> Result<Vec<RawCandidate>, CoreError> {
    let envelope = parse_yts_envelope(body)?;
    let movies = envelope
        .data
        .and_then(|data| data.movies)
        .unwrap_or_default();
    let mut seen_hashes = HashSet::new();
    let mut candidates = Vec::new();
    for movie in movies {
        if let Some(imdb) = expected_imdb {
            let code = movie.imdb_code.trim();
            if !code.is_empty() && !code.eq_ignore_ascii_case(imdb) {
                continue;
            }
        }
        append_movie_candidates(&movie, &mut seen_hashes, &mut candidates);
    }
    Ok(candidates)
}

fn append_movie_candidates(
    movie: &YtsMovie,
    seen_hashes: &mut HashSet<InfoHash>,
    out: &mut Vec<RawCandidate>,
) {
    let title = if !movie.title_english.trim().is_empty() {
        movie.title_english.trim()
    } else {
        movie.title.trim()
    };
    if title.is_empty() {
        return;
    }
    let Some(torrents) = movie.torrents.as_ref() else {
        return;
    };
    for torrent in torrents {
        let Ok(info_hash) = InfoHash::parse(&torrent.hash) else {
            continue;
        };
        if !seen_hashes.insert(info_hash.clone()) {
            continue;
        }
        let _peers = torrent.peers;
        let release_title = format_yts_release_title(
            title,
            movie.year,
            &torrent.quality,
            &torrent.torrent_type,
            &torrent.video_codec,
        );
        let magnet = build_magnet(&info_hash, &release_title);
        let size_bytes = torrent
            .size_bytes
            .filter(|&bytes| bytes > 0)
            .or_else(|| parse_human_size(&torrent.size));
        out.push(RawCandidate {
            name: release_title,
            file_name: None,
            size_bytes,
            locator: Locator::Torrent {
                info_hash: Some(info_hash.clone()),
                source: TorrentSource::Magnet {
                    uri: SensitiveUrl::new(magnet),
                },
            },
            info_hash: Some(info_hash),
            seeders: torrent.seeds,
            origin_label: Some(DISPLAY_NAME.to_owned()),
            cache_hint: None,
            files: Vec::new(),
        });
    }
}

/// Formats a YTS torrent into `"{title} ({year}) {quality} {type} {codec}-YTS"`.
pub fn format_yts_release_title(
    title: &str,
    year: u16,
    quality: &str,
    raw_type: &str,
    raw_codec: &str,
) -> String {
    let clean_quality = if quality.trim().is_empty() {
        "1080p"
    } else {
        quality.trim()
    };
    let normalized_type = match raw_type.trim().to_ascii_lowercase().as_str() {
        "bluray" | "blu-ray" => "BluRay",
        "web" | "webrip" | "" => "WEBRip",
        "web-dl" | "webdl" => "WEB-DL",
        _ => raw_type.trim(),
    };
    let clean_codec = if raw_codec.trim().is_empty() {
        "x264"
    } else {
        raw_codec.trim()
    };
    if year > 0 {
        format!("{title} ({year}) {clean_quality} {normalized_type} {clean_codec}-YTS")
    } else {
        format!("{title} {clean_quality} {normalized_type} {clean_codec}-YTS")
    }
}

fn deserialize_opt_u64<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<u64>, D::Error> {
    let value = Option::<serde_json::Value>::deserialize(deserializer)?;
    Ok(value.and_then(|v| {
        v.as_u64()
            .or_else(|| v.as_str().and_then(|s| s.trim().parse::<u64>().ok()))
    }))
}

fn deserialize_opt_u32<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<u32>, D::Error> {
    let value = Option::<serde_json::Value>::deserialize(deserializer)?;
    Ok(value.and_then(|v| {
        v.as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .or_else(|| v.as_str().and_then(|s| s.trim().parse::<u32>().ok()))
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{collections::HashMap, sync::Arc};

    use axum::{extract::Query, http::StatusCode, routing::get, Router};
    use flasharr_core::domain::{
        media::{ExternalIds, MediaRef},
        ErrorClass,
    };
    use tokio::sync::Mutex;

    const YTS_FIXTURE_OK: &str = r#"{
        "status": "ok",
        "status_message": "Query was successful",
        "data": {
            "movie_count": 1,
            "limit": 50,
            "page_number": 1,
            "movies": [
                {
                    "id": 15553,
                    "url": "https://yts.mx/movies/inception-2010",
                    "imdb_code": "tt1375666",
                    "title": "Inception",
                    "title_english": "Inception",
                    "year": 2010,
                    "torrents": [
                        {
                            "url": "https://yts.mx/torrent/download/ABCDEF0123456789ABCDEF0123456789ABCDEF01",
                            "hash": "ABCDEF0123456789ABCDEF0123456789ABCDEF01",
                            "quality": "1080p",
                            "type": "bluray",
                            "video_codec": "x264",
                            "seeds": 245,
                            "peers": 31,
                            "size": "1.85 GB",
                            "size_bytes": 1986422374
                        },
                        {
                            "hash": "11223344556677889900AABBCCDDEEFF00112233",
                            "quality": "2160p",
                            "type": "web",
                            "video_codec": "x265",
                            "seeds": "98",
                            "peers": "14",
                            "size": "4.62 GB",
                            "size_bytes": "4960686899"
                        }
                    ]
                }
            ]
        }
    }"#;

    const YTS_FIXTURE_EMPTY: &str = r#"{
        "status": "ok",
        "status_message": "Query was successful",
        "data": {
            "movie_count": 0,
            "limit": 50,
            "page_number": 1
        }
    }"#;

    fn movie_query(title: &str, imdb: Option<&str>) -> SearchQuery {
        SearchQuery {
            media: MediaRef {
                kind: MediaKind::Movie,
                ids: ExternalIds {
                    tmdb: Some(27205),
                    tvdb: None,
                    imdb: imdb.map(str::to_owned),
                },
                title: title.to_owned(),
                year: Some(2010),
            },
            target: Target::Movie,
            aliases: Vec::new(),
        }
    }

    #[test]
    fn parses_yts_v2_json_into_descriptive_titles_and_magnets() {
        let candidates = parse_yts_response(YTS_FIXTURE_OK, Some("tt1375666")).unwrap();
        assert_eq!(candidates.len(), 2);

        assert_eq!(candidates[0].name, "Inception (2010) 1080p BluRay x264-YTS");
        assert_eq!(candidates[0].size_bytes, Some(1_986_422_374));
        assert_eq!(candidates[0].seeders, Some(245));
        assert_eq!(candidates[0].origin_label.as_deref(), Some("YTS"));
        assert_eq!(
            candidates[0].info_hash.as_ref().map(InfoHash::as_str),
            Some("abcdef0123456789abcdef0123456789abcdef01")
        );
        match &candidates[0].locator {
            Locator::Torrent {
                source: TorrentSource::Magnet { uri },
                ..
            } => assert!(uri
                .expose()
                .starts_with("magnet:?xt=urn:btih:abcdef0123456789abcdef0123456789abcdef01")),
            other => panic!("expected magnet locator, got {other:?}"),
        }

        assert_eq!(candidates[1].name, "Inception (2010) 2160p WEBRip x265-YTS");
        assert_eq!(candidates[1].size_bytes, Some(4_960_686_899));
        assert_eq!(candidates[1].seeders, Some(98));
    }

    #[test]
    fn empty_movie_count_without_movies_array_returns_empty_vec() {
        let candidates = parse_yts_response(YTS_FIXTURE_EMPTY, None).unwrap();
        assert!(candidates.is_empty());
    }

    #[tokio::test]
    async fn axum_contract_routes_imdb_id_when_present_and_title_otherwise() {
        let seen_terms: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let seen_clone = Arc::clone(&seen_terms);
        let app = Router::new().route(
            "/api/v2/list_movies.json",
            get(move |Query(params): Query<HashMap<String, String>>| {
                let seen = Arc::clone(&seen_clone);
                async move {
                    if let Some(term) = params.get("query_term") {
                        seen.lock().await.push(term.clone());
                    }
                    ([("content-type", "application/json")], YTS_FIXTURE_OK)
                }
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let base = format!("http://{addr}");

        let by_imdb = YtsSource::new(
            SourceId::new("yts-imdb").unwrap(),
            &base,
            MIN_REQUEST_INTERVAL,
        )
        .unwrap();
        let res1 = by_imdb
            .search(&movie_query("Inception", Some("tt1375666")))
            .await
            .unwrap();
        assert_eq!(res1.len(), 2);

        let by_title = YtsSource::new(
            SourceId::new("yts-title").unwrap(),
            &base,
            MIN_REQUEST_INTERVAL,
        )
        .unwrap();
        let res2 = by_title
            .search(&movie_query("Inception", None))
            .await
            .unwrap();
        assert_eq!(res2.len(), 2);

        let health = YtsSource::new(
            SourceId::new("yts-health").unwrap(),
            &base,
            MIN_REQUEST_INTERVAL,
        )
        .unwrap()
        .check()
        .await;
        assert!(health.healthy);

        let recorded = seen_terms.lock().await.clone();
        assert_eq!(
            recorded,
            vec!["tt1375666".to_owned(), "Inception".to_owned()]
        );
    }

    #[tokio::test]
    async fn axum_contract_maps_rate_limit_challenge_and_strict_ssrf_errors() {
        let app = Router::new()
            .route(
                "/rate/api/v2/list_movies.json",
                get(|| async { (StatusCode::TOO_MANY_REQUESTS, "slow down") }),
            )
            .route(
                "/cf/api/v2/list_movies.json",
                get(|| async {
                    (
                        StatusCode::OK,
                        "<html><head><title>Just a moment...</title></head></html>",
                    )
                }),
            );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

        let limited = YtsSource::new(
            SourceId::new("yts-429").unwrap(),
            &format!("http://{addr}/rate"),
            MIN_REQUEST_INTERVAL,
        )
        .unwrap();
        let err = limited
            .search(&movie_query("Inception", None))
            .await
            .unwrap_err();
        assert!(matches!(err.class(), ErrorClass::RateLimited { .. }));

        let challenged = YtsSource::new(
            SourceId::new("yts-cf").unwrap(),
            &format!("http://{addr}/cf"),
            MIN_REQUEST_INTERVAL,
        )
        .unwrap();
        let err = challenged
            .search(&movie_query("Inception", None))
            .await
            .unwrap_err();
        assert_eq!(err.class(), &ErrorClass::Unavailable);

        let strict_ssrf = YtsSource::new(
            SourceId::new("yts-ssrf").unwrap(),
            &format!("http://{addr}/rate"),
            MIN_REQUEST_INTERVAL,
        )
        .unwrap()
        .with_strict_public_only(true);
        let err = strict_ssrf
            .search(&movie_query("Inception", None))
            .await
            .unwrap_err();
        assert_eq!(err.class(), &ErrorClass::Invalid);
    }
}
