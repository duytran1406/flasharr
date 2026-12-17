//! OpenSubtitles.com REST API v1 subtitle adapter (`PLUGIN = "opensubtitles"`).
//!
//! Uses `Api-Key` header authentication and `User-Agent: Flasharr v3.0.0` via
//! [`crate::common::http::build_client`], queries `GET /api/v1/subtitles`,
//! resolves download tickets through `POST /api/v1/download`, and fetches the
//! temporary subtitle link safely through [`crate::common::net_guard::fetch_checked`].

use std::time::Duration;

use flasharr_core::{domain::CoreError, ports::Secret};
use reqwest::{header, Client, Response, Url};
use serde::{Deserialize, Serialize};

use crate::common::{
    http::{build_client, transport_error, HttpProfile, RedirectRule},
    net_guard::{fetch_checked, FetchPolicy},
};

use super::{
    archive::extract_subtitle,
    models::{
        decode_download_id, encode_download_id, endpoint_url, format_language_list,
        infer_format_from_filename, map_http_error, normalize_imdb_numeric, normalize_lang,
        parse_base_url, SubtitleCandidate, SubtitlePayload, SubtitleQuery, MAX_SUBTITLE_BYTES,
        USER_AGENT,
    },
};

/// Stable plugin identifier for OpenSubtitles.com REST v1.
pub const PLUGIN: &str = "opensubtitles";

/// Default OpenSubtitles REST API v1 base URL.
pub const DEFAULT_BASE_URL: &str = "https://api.opensubtitles.com";

const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

/// Typed OpenSubtitles REST API v1 client.
#[derive(Clone)]
pub struct OpenSubtitlesClient {
    base_url: Url,
    api_key: Secret,
    http: Client,
}

impl OpenSubtitlesClient {
    /// Builds a client against `base_url` (or [`DEFAULT_BASE_URL`] if empty).
    /// Performs no network I/O.
    pub fn new(base_url: &str, api_key: Secret) -> Result<Self, CoreError> {
        if api_key.expose().trim().is_empty() {
            return Err(CoreError::auth("OpenSubtitles API key is not set."));
        }
        let effective = if base_url.trim().is_empty() {
            DEFAULT_BASE_URL
        } else {
            base_url.trim()
        };
        let parsed_base = parse_base_url(effective, PLUGIN)?;
        let http = build_client(&HttpProfile {
            name: PLUGIN,
            timeout: REQUEST_TIMEOUT,
            connect_timeout: CONNECT_TIMEOUT,
            user_agent: USER_AGENT,
            redirects: RedirectRule::SameOriginOnly,
        })?;
        Ok(Self {
            base_url: parsed_base,
            api_key,
            http,
        })
    }

    /// Stable provider identifier (`"opensubtitles"`).
    pub fn id(&self) -> &'static str {
        PLUGIN
    }

    /// Configured API origin.
    pub fn base_url(&self) -> &Url {
        &self.base_url
    }

    /// Searches `GET /api/v1/subtitles` for matching subtitle candidates.
    pub async fn search(&self, query: &SubtitleQuery) -> Result<Vec<SubtitleCandidate>, CoreError> {
        let mut url = endpoint_url(&self.base_url, PLUGIN, "/api/v1/subtitles")?;
        append_search_params(&mut url, query);

        let response = self
            .http
            .get(url)
            .header("Api-Key", self.api_key.expose().trim())
            .header(header::ACCEPT, "application/json")
            .send()
            .await
            .map_err(|err| transport_error(PLUGIN, "subtitle search", &err))?;

        let body = self.read_json_bytes(response).await?;
        let parsed: SearchResponse = serde_json::from_slice(&body)
            .map_err(|_| CoreError::unavailable("opensubtitles: malformed search JSON response"))?;
        Ok(map_candidates(parsed, query))
    }

    /// Requests a temporary link via `POST /api/v1/download` and fetches + extracts
    /// the subtitle bytes via [`fetch_checked`] and [`extract_subtitle`].
    pub async fn download(&self, download_id: &str) -> Result<SubtitlePayload, CoreError> {
        let (raw_id, episode_tag) = decode_download_id(download_id);
        let file_id: u64 = raw_id.trim().parse().map_err(|_| {
            CoreError::invalid("opensubtitles: download_id must be a numeric file_id")
        })?;

        let post_url = endpoint_url(&self.base_url, PLUGIN, "/api/v1/download")?;
        let response = self
            .http
            .post(post_url)
            .header("Api-Key", self.api_key.expose().trim())
            .header(header::ACCEPT, "application/json")
            .json(&DownloadRequest { file_id })
            .send()
            .await
            .map_err(|err| transport_error(PLUGIN, "download ticket request", &err))?;

        let body = self.read_json_bytes(response).await?;
        let ticket: DownloadResponse = serde_json::from_slice(&body)
            .map_err(|_| CoreError::unavailable("opensubtitles: malformed download ticket JSON"))?;
        let link = ticket.link.trim();
        if link.is_empty() {
            return Err(CoreError::unavailable(
                "opensubtitles: download ticket returned an empty link",
            ));
        }

        let policy = FetchPolicy {
            allow_private_origin: Some(&self.base_url),
            allow_cross_origin: true,
            api_key: None,
            max_bytes: MAX_SUBTITLE_BYTES,
            content_types: &[],
        };
        let fetched = fetch_checked(link, &policy).await?;
        extract_subtitle(&fetched.bytes, episode_tag)
    }

    /// Lightweight health probe (`GET /api/v1/infos/formats`) verifying the API key.
    pub async fn health_probe(&self) -> Result<(), CoreError> {
        let url = endpoint_url(&self.base_url, PLUGIN, "/api/v1/infos/formats")?;
        let response = self
            .http
            .get(url)
            .header("Api-Key", self.api_key.expose().trim())
            .header(header::ACCEPT, "application/json")
            .send()
            .await
            .map_err(|err| transport_error(PLUGIN, "health probe", &err))?;
        let _ = self.read_json_bytes(response).await?;
        Ok(())
    }

    async fn read_json_bytes(&self, response: Response) -> Result<Vec<u8>, CoreError> {
        let status = response.status();
        let headers = response.headers().clone();
        let bytes = response
            .bytes()
            .await
            .map_err(|err| transport_error(PLUGIN, "reading response", &err))?;
        if !status.is_success() {
            let detail = extract_error_message(&bytes);
            return Err(map_http_error(
                PLUGIN,
                status,
                &headers,
                detail.as_deref(),
                Some(self.api_key.expose()),
            ));
        }
        Ok(bytes.to_vec())
    }
}

fn append_search_params(url: &mut Url, query: &SubtitleQuery) {
    let languages = format_language_list(&query.languages, false);
    let mut pairs = url.query_pairs_mut();
    pairs.append_pair("languages", &languages);
    if let Some(tmdb_id) = query.effective_tmdb_id() {
        pairs.append_pair("tmdb_id", &tmdb_id.to_string());
    }
    if let Some(imdb_num) = query.effective_imdb_id().and_then(normalize_imdb_numeric) {
        pairs.append_pair("imdb_id", &imdb_num);
    }
    if let Some(season) = query.season {
        pairs.append_pair("season_number", &season.to_string());
    }
    if let Some(episode) = query.episode {
        pairs.append_pair("episode_number", &episode.to_string());
    }
    let title = query.effective_title();
    if !title.is_empty() {
        pairs.append_pair("query", title);
    }
    if let Some(year) = query.effective_year() {
        pairs.append_pair("year", &year.to_string());
    }
    if !query.include_hearing_impaired {
        pairs.append_pair("hearing_impaired", "exclude");
    }
}

fn map_candidates(resp: SearchResponse, query: &SubtitleQuery) -> Vec<SubtitleCandidate> {
    let ep_tag = query.episode_tag();
    let fallback_title = query.effective_title();
    let mut out = Vec::new();

    for item in resp.data {
        let Some(attrs) = item.attributes else {
            continue;
        };
        let hearing_impaired = attrs.hearing_impaired.unwrap_or(false);
        if !query.include_hearing_impaired && hearing_impaired {
            continue;
        }
        let Some(language) = attrs.language.as_deref().and_then(normalize_lang) else {
            continue;
        };
        let forced = attrs.foreign_parts_only.unwrap_or(false);
        let download_count = attrs.download_count.unwrap_or(0);
        let hash_matched = attrs.moviehash_match.unwrap_or(false);
        let release_attr = attrs
            .release
            .as_deref()
            .map(str::trim)
            .filter(|r| !r.is_empty());

        for file in attrs.files {
            let Some(file_id) = file.file_id else {
                continue;
            };
            let file_name = file.file_name.as_deref().unwrap_or("");
            let release_name = release_attr
                .or_else(|| {
                    let trimmed = file_name.trim();
                    (!trimmed.is_empty()).then_some(trimmed)
                })
                .unwrap_or(fallback_title)
                .to_owned();
            let format = infer_format_from_filename(file_name).to_owned();
            out.push(SubtitleCandidate {
                provider: PLUGIN.to_owned(),
                download_id: encode_download_id(&file_id.to_string(), ep_tag),
                language: language.clone(),
                release_name,
                format,
                hearing_impaired,
                forced,
                download_count,
                hash_matched,
            });
        }
    }
    out
}

fn extract_error_message(bytes: &[u8]) -> Option<String> {
    let parsed: ApiErrorBody = serde_json::from_slice(bytes).ok()?;
    parsed
        .message
        .or(parsed.error)
        .or_else(|| parsed.errors.into_iter().next())
}

#[derive(Debug, Deserialize)]
struct SearchResponse {
    #[serde(default)]
    data: Vec<SubtitleDataItem>,
}

#[derive(Debug, Deserialize)]
struct SubtitleDataItem {
    attributes: Option<SubtitleAttributes>,
}

#[derive(Debug, Deserialize)]
struct SubtitleAttributes {
    language: Option<String>,
    download_count: Option<u64>,
    hearing_impaired: Option<bool>,
    foreign_parts_only: Option<bool>,
    moviehash_match: Option<bool>,
    release: Option<String>,
    #[serde(default)]
    files: Vec<SubtitleFileEntry>,
}

#[derive(Debug, Deserialize)]
struct SubtitleFileEntry {
    file_id: Option<u64>,
    file_name: Option<String>,
}

#[derive(Debug, Serialize)]
struct DownloadRequest {
    file_id: u64,
}

#[derive(Debug, Deserialize)]
struct DownloadResponse {
    link: String,
}

#[derive(Debug, Deserialize)]
struct ApiErrorBody {
    message: Option<String>,
    error: Option<String>,
    #[serde(default)]
    errors: Vec<String>,
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use axum::{
        extract::{Query, State},
        http::{HeaderMap, StatusCode},
        response::IntoResponse,
        routing::{get, post},
        Json, Router,
    };
    use flasharr_core::domain::ErrorClass;
    use serde_json::json;
    use std::collections::HashMap;

    use crate::subtitles::archive::tests::build_zip;

    #[derive(Clone)]
    struct FakeState {
        base_url: String,
        expected_key: String,
    }

    async fn spawn_fake_opensubtitles(expected_key: &str) -> String {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let base_url = format!("http://{addr}");
        let state = FakeState {
            base_url: base_url.clone(),
            expected_key: expected_key.to_owned(),
        };
        let app = Router::new()
            .route("/api/v1/subtitles", get(handle_search))
            .route("/api/v1/download", post(handle_download))
            .route("/api/v1/infos/formats", get(handle_formats))
            .route("/cdn/sub-vi.srt", get(handle_cdn_srt))
            .route("/cdn/pack.zip", get(handle_cdn_zip))
            .with_state(state);
        tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });
        base_url
    }

    fn auth_failure(headers: &HeaderMap, state: &FakeState) -> Option<axum::response::Response> {
        let ua = headers
            .get(axum::http::header::USER_AGENT)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        assert_eq!(ua, USER_AGENT);
        let key = headers
            .get("Api-Key")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        if key == "RATE_LIMITED_KEY" {
            return Some(
                (
                    StatusCode::TOO_MANY_REQUESTS,
                    [(axum::http::header::RETRY_AFTER, "42")],
                    Json(json!({"message": "Rate limit hit for key RATE_LIMITED_KEY"})),
                )
                    .into_response(),
            );
        }
        if key != state.expected_key {
            return Some(
                (
                    StatusCode::UNAUTHORIZED,
                    [(axum::http::header::RETRY_AFTER, "0")],
                    Json(json!({"message": format!("Invalid Api-Key {key}")})),
                )
                    .into_response(),
            );
        }
        None
    }

    async fn handle_search(
        State(state): State<FakeState>,
        headers: HeaderMap,
        Query(params): Query<HashMap<String, String>>,
    ) -> impl IntoResponse {
        if let Some(resp) = auth_failure(&headers, &state) {
            return resp;
        }
        assert_eq!(params.get("languages").map(String::as_str), Some("vi,en"));
        assert_eq!(params.get("tmdb_id").map(String::as_str), Some("1399"));
        assert_eq!(params.get("imdb_id").map(String::as_str), Some("944947"));
        assert_eq!(params.get("season_number").map(String::as_str), Some("1"));
        assert_eq!(params.get("episode_number").map(String::as_str), Some("2"));

        Json(json!({
            "total_count": 2,
            "data": [
                {
                    "id": "101",
                    "attributes": {
                        "language": "vi",
                        "download_count": 1820,
                        "hearing_impaired": false,
                        "foreign_parts_only": false,
                        "moviehash_match": true,
                        "release": "Game.of.Thrones.S01E02.1080p.BluRay.x264-ROVERS",
                        "files": [{ "file_id": 7001, "file_name": "GoT.S01E02.vi.srt" }]
                    }
                },
                {
                    "id": "102",
                    "attributes": {
                        "language": "en",
                        "download_count": 940,
                        "hearing_impaired": true,
                        "foreign_parts_only": false,
                        "moviehash_match": false,
                        "release": "Game.of.Thrones.S01E02.1080p.WEB-DL",
                        "files": [{ "file_id": 7002, "file_name": "GoT.S01E02.en.ass" }]
                    }
                }
            ]
        }))
        .into_response()
    }

    async fn handle_download(
        State(state): State<FakeState>,
        headers: HeaderMap,
        Json(body): Json<serde_json::Value>,
    ) -> impl IntoResponse {
        if let Some(resp) = auth_failure(&headers, &state) {
            return resp;
        }
        match body["file_id"].as_u64().unwrap_or(0) {
            7001 => Json(json!({ "link": format!("{}/cdn/sub-vi.srt", state.base_url) }))
                .into_response(),
            7002 => {
                Json(json!({ "link": format!("{}/cdn/pack.zip", state.base_url) })).into_response()
            }
            9999 => Json(json!({ "link": "http://127.0.0.1:9/ssrf-blocked.srt" })).into_response(),
            _ => (StatusCode::NOT_FOUND, Json(json!({"message": "not found"}))).into_response(),
        }
    }

    async fn handle_formats(
        State(state): State<FakeState>,
        headers: HeaderMap,
    ) -> impl IntoResponse {
        if let Some(resp) = auth_failure(&headers, &state) {
            return resp;
        }
        Json(json!({ "data": { "output_formats": ["srt", "ass", "vtt"] } })).into_response()
    }

    async fn handle_cdn_srt() -> &'static str {
        "1\n00:00:01,000 --> 00:00:03,500\nCon đường vương quyền.\n"
    }

    async fn handle_cdn_zip() -> Vec<u8> {
        build_zip(&[
            (
                "GoT.S01E01.srt",
                b"1\n00:00:01,000 --> 00:00:03,000\nWrong episode 1\n".as_slice(),
            ),
            (
                "GoT.S01E02.srt",
                b"1\n00:00:01,000 --> 00:00:03,000\nThe Kingsroad exact episode 2\n".as_slice(),
            ),
        ])
    }

    #[tokio::test]
    async fn search_download_and_health_work_for_vi_and_en() {
        let base = spawn_fake_opensubtitles("OS_SECRET_KEY_123").await;
        let client = OpenSubtitlesClient::new(&base, Secret::new("OS_SECRET_KEY_123")).unwrap();

        client.health_probe().await.unwrap();

        let mut query = SubtitleQuery::episode("Game of Thrones", 1, 2, Some(1399));
        query.imdb_id = Some("tt0944947".to_owned());
        let results = client.search(&query).await.unwrap();
        assert_eq!(results.len(), 2);
        assert_eq!(results[0].language, "vi");
        assert!(results[0].hash_matched);
        assert_eq!(results[0].download_id, "7001#S01E02");
        assert_eq!(results[1].language, "en");
        assert_eq!(results[1].format, "ass");
        assert!(results[1].hearing_impaired);

        // Exclude HI filter
        query.include_hearing_impaired = false;
        let non_hi = client.search(&query).await.unwrap();
        assert_eq!(non_hi.len(), 1);
        assert_eq!(non_hi[0].language, "vi");

        // Raw SRT download
        let vi_sub = client.download(&results[0].download_id).await.unwrap();
        assert_eq!(vi_sub.format, "srt");
        assert!(std::str::from_utf8(&vi_sub.bytes)
            .unwrap()
            .contains("Con đường vương quyền."));

        // ZIP-wrapped episode pack download selects S01E02
        let en_sub = client.download(&results[1].download_id).await.unwrap();
        assert_eq!(en_sub.format, "srt");
        assert!(std::str::from_utf8(&en_sub.bytes)
            .unwrap()
            .contains("exact episode 2"));

        // SSRF check when temporary link targets another loopback port
        let ssrf_err = client.download("9999").await.unwrap_err();
        assert_eq!(ssrf_err.class(), &ErrorClass::Invalid);
    }

    #[tokio::test]
    async fn maps_401_and_429_without_leaking_api_key() {
        let base = spawn_fake_opensubtitles("VALID_OS_KEY").await;

        let bad = OpenSubtitlesClient::new(&base, Secret::new("BAD_SECRET_OS_777")).unwrap();
        let err = bad
            .search(&SubtitleQuery::movie("Fight Club", Some(1999), Some(550)))
            .await
            .unwrap_err();
        assert_eq!(err.class(), &ErrorClass::Auth);
        assert!(!err.message().contains("BAD_SECRET_OS_777"));
        assert!(!format!("{err:?}").contains("BAD_SECRET_OS_777"));

        let limited = OpenSubtitlesClient::new(&base, Secret::new("RATE_LIMITED_KEY")).unwrap();
        let err_429 = limited.health_probe().await.unwrap_err();
        assert_eq!(
            err_429.class(),
            &ErrorClass::RateLimited {
                retry_after: Duration::from_secs(42)
            }
        );
        assert!(!err_429.message().contains("RATE_LIMITED_KEY"));
    }
}
