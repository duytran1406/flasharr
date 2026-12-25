//! Subdl v1 JSON subtitle adapter (`PLUGIN = "subdl"`).
//!
//! Queries `GET /api/v1/subtitles` on `api.subdl.com` (strong Vietnamese `VI` and
//! English `EN` catalog) and downloads `.zip` subtitle archives from `dl.subdl.com`
//! via [`crate::common::net_guard::fetch_checked`] + [`super::archive::extract_subtitle`],
//! ensuring `api_key` never leaks into any error message.

use std::time::Duration;

use flasharr_core::{
    domain::{media::MediaKind, CoreError},
    ports::Secret,
};
use reqwest::{header, Client, Response, Url};
use serde::Deserialize;

use crate::common::{
    http::{build_client, same_origin, transport_error, HttpProfile, RedirectRule},
    net_guard::{fetch_checked, FetchPolicy},
};

use super::{
    archive::extract_subtitle,
    models::{
        decode_download_id, encode_download_id, endpoint_url, format_language_list,
        infer_format_from_filename, map_http_error, normalize_imdb_tt, normalize_lang,
        parse_base_url, redact_secret, SubtitleCandidate, SubtitlePayload, SubtitleQuery,
        MAX_SUBTITLE_BYTES, USER_AGENT,
    },
};

/// Stable plugin identifier for Subdl.
pub const PLUGIN: &str = "subdl";

/// Default Subdl JSON API base URL.
pub const DEFAULT_API_BASE: &str = "https://api.subdl.com";

/// Default Subdl ZIP archive download base URL.
pub const DEFAULT_DL_BASE: &str = "https://dl.subdl.com";

const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

/// Typed Subdl v1 JSON API + ZIP download client.
#[derive(Clone)]
pub struct SubdlClient {
    api_base: Url,
    dl_base: Url,
    api_key: Secret,
    http: Client,
}

impl SubdlClient {
    /// Builds a client against `api_base` and `dl_base`.
    ///
    /// When `api_base` is empty, defaults to [`DEFAULT_API_BASE`] (`https://api.subdl.com`).
    /// When `dl_base` is empty, defaults to [`DEFAULT_DL_BASE`] (`https://dl.subdl.com`)
    /// unless a custom `api_base` was supplied, in which case `dl_base` mirrors `api_base`.
    /// Performs no network I/O.
    pub fn new(api_base: &str, dl_base: &str, api_key: Secret) -> Result<Self, CoreError> {
        if api_key.expose().trim().is_empty() {
            return Err(CoreError::auth("Subdl API key is not set."));
        }
        let custom_api = !api_base.trim().is_empty();
        let effective_api = if custom_api {
            api_base.trim()
        } else {
            DEFAULT_API_BASE
        };
        let parsed_api = parse_base_url(effective_api, PLUGIN)?;
        let parsed_dl = if !dl_base.trim().is_empty() {
            parse_base_url(dl_base.trim(), PLUGIN)?
        } else if custom_api {
            parsed_api.clone()
        } else {
            parse_base_url(DEFAULT_DL_BASE, PLUGIN)?
        };
        let http = build_client(&HttpProfile {
            name: PLUGIN,
            timeout: REQUEST_TIMEOUT,
            connect_timeout: CONNECT_TIMEOUT,
            user_agent: USER_AGENT,
            redirects: RedirectRule::SameOriginOnly,
        })?;
        Ok(Self {
            api_base: parsed_api,
            dl_base: parsed_dl,
            api_key,
            http,
        })
    }

    /// Stable provider identifier (`"subdl"`).
    pub fn id(&self) -> &'static str {
        PLUGIN
    }

    /// Configured JSON API base URL.
    pub fn api_base(&self) -> &Url {
        &self.api_base
    }

    /// Configured ZIP download base URL.
    pub fn dl_base(&self) -> &Url {
        &self.dl_base
    }

    /// Queries `GET /api/v1/subtitles` for `VI` / `EN` (or requested) subtitles.
    pub async fn search(&self, query: &SubtitleQuery) -> Result<Vec<SubtitleCandidate>, CoreError> {
        let mut url = endpoint_url(&self.api_base, PLUGIN, "/api/v1/subtitles")?;
        append_search_params(&mut url, query, self.api_key.expose().trim());

        let response = self
            .http
            .get(url)
            .header(header::ACCEPT, "application/json")
            .send()
            .await
            .map_err(|err| transport_error(PLUGIN, "subtitle search", &err))?;

        let body = self.read_response_bytes(response).await?;
        let parsed: SubdlSearchResponse = serde_json::from_slice(&body)
            .map_err(|_| CoreError::unavailable("subdl: malformed search JSON response"))?;

        if !parsed.status.unwrap_or(true) {
            return classify_logical_failure(
                parsed.error.or(parsed.message).as_deref(),
                self.api_key.expose(),
            );
        }
        Ok(map_candidates(parsed.subtitles, query))
    }

    /// Downloads a Subdl `.zip` archive from `dl_base` via [`fetch_checked`] and
    /// extracts the target `.srt` / `.ass` / `.vtt` subtitle in memory.
    pub async fn download(&self, download_id: &str) -> Result<SubtitlePayload, CoreError> {
        let (raw_path, episode_tag) = decode_download_id(download_id);
        let target_url = self.resolve_download_url(raw_path)?;
        let api_key = self.api_key.expose().trim();

        let policy = FetchPolicy {
            allow_private_origin: Some(&self.dl_base),
            allow_cross_origin: false,
            api_key: Some(api_key),
            max_bytes: MAX_SUBTITLE_BYTES,
            content_types: &[],
        };
        let fetched = fetch_checked(target_url.as_str(), &policy)
            .await
            .map_err(|err| map_download_error(err, api_key))?;
        extract_subtitle(&fetched.bytes, episode_tag)
    }

    /// Health probe verifying API reachability and key validity.
    pub async fn health_probe(&self) -> Result<(), CoreError> {
        let mut url = endpoint_url(&self.api_base, PLUGIN, "/api/v1/subtitles")?;
        {
            let mut pairs = url.query_pairs_mut();
            pairs.append_pair("api_key", self.api_key.expose().trim());
            pairs.append_pair("tmdb_id", "550");
            pairs.append_pair("type", "movie");
            pairs.append_pair("languages", "EN");
            pairs.append_pair("subs_per_page", "1");
        }
        let response = self
            .http
            .get(url)
            .header(header::ACCEPT, "application/json")
            .send()
            .await
            .map_err(|err| transport_error(PLUGIN, "health probe", &err))?;

        let body = self.read_response_bytes(response).await?;
        let parsed: SubdlSearchResponse = serde_json::from_slice(&body)
            .map_err(|_| CoreError::unavailable("subdl: malformed health probe response"))?;
        if !parsed.status.unwrap_or(true) {
            let _ = classify_logical_failure(
                parsed.error.or(parsed.message).as_deref(),
                self.api_key.expose(),
            )?;
        }
        Ok(())
    }

    fn resolve_download_url(&self, raw_path: &str) -> Result<Url, CoreError> {
        let trimmed = raw_path.trim();
        if trimmed.is_empty() || trimmed.contains("..") {
            return Err(CoreError::invalid("subdl: invalid subtitle download path"));
        }
        if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
            let url = Url::parse(trimmed)
                .map_err(|_| CoreError::invalid("subdl: malformed download URL"))?;
            if !same_origin(&self.dl_base, &url) {
                return Err(CoreError::invalid(
                    "subdl: download URL does not match configured download origin",
                ));
            }
            return Ok(url);
        }
        let rel = if trimmed.starts_with('/') {
            trimmed.to_owned()
        } else {
            format!("/subtitle/{trimmed}")
        };
        let (path_part, query_part) = match rel.split_once('?') {
            Some((path, query)) => (path, Some(query)),
            None => (rel.as_str(), None),
        };
        let mut url = endpoint_url(&self.dl_base, PLUGIN, path_part)?;
        if let Some(query) = query_part.filter(|q| !q.is_empty()) {
            url.set_query(Some(query));
        }
        Ok(url)
    }

    async fn read_response_bytes(&self, response: Response) -> Result<Vec<u8>, CoreError> {
        let status = response.status();
        let headers = response.headers().clone();
        let bytes = response
            .bytes()
            .await
            .map_err(|err| transport_error(PLUGIN, "reading response", &err))?;
        if !status.is_success() {
            let detail = extract_error_text(&bytes);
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

fn map_download_error(err: CoreError, secret_key: &str) -> CoreError {
    let msg = err.message();
    if let Some(raw_code) = msg.strip_prefix("the fetch answered HTTP ") {
        if let Ok(code) = raw_code.trim().parse::<u16>() {
            return match code {
                404 => CoreError::not_found("subdl: subtitle archive not found (HTTP 404)"),
                401 | 403 => CoreError::auth(format!(
                    "subdl: download rejected by Subdl (HTTP {code})"
                )),
                429 => CoreError::rate_limited(
                    Duration::from_secs(60),
                    "subdl: download rate limit exceeded (HTTP 429)",
                ),
                500..=599 => {
                    CoreError::transient(format!("subdl: download upstream error (HTTP {code})"))
                }
                _ => CoreError::invalid(format!("subdl: download rejected (HTTP {code})")),
            };
        }
    }
    let cleaned = redact_secret(msg, Some(secret_key));
    CoreError::unavailable(format!("subdl: {cleaned}"))
}

fn append_search_params(url: &mut Url, query: &SubtitleQuery, api_key: &str) {
    let is_tv =
        query.media.kind == MediaKind::Series || query.season.is_some() || query.episode.is_some();
    let media_type = if is_tv { "tv" } else { "movie" };
    let languages = format_language_list(&query.languages, true);

    let mut pairs = url.query_pairs_mut();
    pairs.append_pair("api_key", api_key);
    if let Some(tmdb_id) = query.effective_tmdb_id() {
        pairs.append_pair("tmdb_id", &tmdb_id.to_string());
    }
    if let Some(imdb_tt) = query.effective_imdb_id().and_then(normalize_imdb_tt) {
        pairs.append_pair("imdb_id", &imdb_tt);
    }
    let title = query.effective_title();
    if !title.is_empty() {
        pairs.append_pair("film_name", title);
    }
    if let Some(year) = query.effective_year() {
        pairs.append_pair("year", &year.to_string());
    }
    pairs.append_pair("type", media_type);
    if let Some(season) = query.season {
        pairs.append_pair("season_number", &season.to_string());
    }
    if let Some(episode) = query.episode {
        pairs.append_pair("episode_number", &episode.to_string());
    }
    pairs.append_pair("languages", &languages);
    pairs.append_pair("subs_per_page", "30");
}

fn classify_logical_failure(
    raw_msg: Option<&str>,
    secret_key: &str,
) -> Result<Vec<SubtitleCandidate>, CoreError> {
    let cleaned = redact_secret(raw_msg.unwrap_or("request failed"), Some(secret_key));
    let lower = cleaned.to_ascii_lowercase();
    if lower.contains("api key")
        || lower.contains("api_key")
        || lower.contains("invalid key")
        || lower.contains("unauthorized")
    {
        return Err(CoreError::auth(format!("subdl: {cleaned}")));
    }
    if lower.contains("rate") || lower.contains("too many") || lower.contains("limit") {
        return Err(CoreError::rate_limited(
            Duration::from_secs(60),
            format!("subdl: {cleaned}"),
        ));
    }
    if lower.contains("can't find") || lower.contains("not found") || lower.contains("no subtitle")
    {
        return Ok(Vec::new());
    }
    Err(CoreError::unavailable(format!("subdl: {cleaned}")))
}

fn map_candidates(items: Vec<SubdlSubtitleItem>, query: &SubtitleQuery) -> Vec<SubtitleCandidate> {
    let ep_tag = query.episode_tag();
    let fallback_title = query.effective_title();
    let mut out = Vec::new();

    for item in items {
        let hearing_impaired = item.hi.unwrap_or(false);
        if !query.include_hearing_impaired && hearing_impaired {
            continue;
        }
        if episode_explicitly_mismatches(&item, query) {
            continue;
        }
        let raw_url = item.url.as_deref().map(str::trim).unwrap_or("");
        if raw_url.is_empty() || raw_url.contains("..") {
            continue;
        }
        let Some(language) = item
            .language
            .as_deref()
            .and_then(normalize_lang)
            .or_else(|| item.lang.as_deref().and_then(normalize_lang))
        else {
            continue;
        };
        let release_name = item
            .release_name
            .as_deref()
            .or(item.name.as_deref())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(fallback_title)
            .to_owned();
        let format = infer_format_from_filename(&release_name).to_owned();

        out.push(SubtitleCandidate {
            provider: PLUGIN.to_owned(),
            download_id: encode_download_id(raw_url, ep_tag),
            language,
            release_name,
            format,
            hearing_impaired,
            forced: false,
            download_count: item.download_count.unwrap_or(0),
            hash_matched: false,
        });
    }
    out
}

fn episode_explicitly_mismatches(item: &SubdlSubtitleItem, query: &SubtitleQuery) -> bool {
    if let (Some(q_season), Some(i_season)) = (query.season, item.season) {
        if i_season > 0 && i_season != q_season {
            return true;
        }
    }
    if let (Some(q_ep), Some(i_ep)) = (query.episode, item.episode) {
        if i_ep > 0 && i_ep != q_ep {
            return true;
        }
    }
    false
}

fn extract_error_text(bytes: &[u8]) -> Option<String> {
    let parsed: SubdlErrorBody = serde_json::from_slice(bytes).ok()?;
    parsed.error.or(parsed.message)
}

#[derive(Debug, Deserialize)]
struct SubdlSearchResponse {
    status: Option<bool>,
    error: Option<String>,
    message: Option<String>,
    #[serde(default)]
    subtitles: Vec<SubdlSubtitleItem>,
}

#[derive(Debug, Deserialize)]
struct SubdlSubtitleItem {
    release_name: Option<String>,
    name: Option<String>,
    lang: Option<String>,
    language: Option<String>,
    url: Option<String>,
    hi: Option<bool>,
    season: Option<u32>,
    episode: Option<u32>,
    download_count: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct SubdlErrorBody {
    error: Option<String>,
    message: Option<String>,
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use axum::{
        extract::{Query, State},
        http::StatusCode,
        response::IntoResponse,
        routing::get,
        Json, Router,
    };
    use flasharr_core::domain::ErrorClass;
    use serde_json::json;
    use std::collections::HashMap;

    use crate::subtitles::archive::tests::build_zip;

    #[derive(Clone)]
    struct FakeSubdlState {
        expected_key: String,
    }

    async fn spawn_fake_subdl(expected_key: &str) -> (String, String) {
        let api_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let api_url = format!("http://{}", api_listener.local_addr().unwrap());
        let dl_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let dl_url = format!("http://{}", dl_listener.local_addr().unwrap());

        let state = FakeSubdlState {
            expected_key: expected_key.to_owned(),
        };
        let api_app = Router::new()
            .route("/api/v1/subtitles", get(handle_api_search))
            .with_state(state);
        let dl_app = Router::new()
            .route("/subtitle/33001-vi.zip", get(handle_dl_vi_zip))
            .route("/subtitle/33002-en.zip", get(handle_dl_en_zip))
            .route("/subtitle/signed.zip", get(handle_dl_signed_zip))
            .route(
                "/subtitle/missing-404.zip",
                get(|| async { (StatusCode::NOT_FOUND, "not found") }),
            )
            .route(
                "/subtitle/forbidden-403.zip",
                get(|| async { (StatusCode::FORBIDDEN, "download_token_required") }),
            );

        tokio::spawn(async move {
            axum::serve(api_listener, api_app).await.unwrap();
        });
        tokio::spawn(async move {
            axum::serve(dl_listener, dl_app).await.unwrap();
        });
        (api_url, dl_url)
    }

    async fn handle_api_search(
        State(state): State<FakeSubdlState>,
        Query(params): Query<HashMap<String, String>>,
    ) -> impl IntoResponse {
        let key = params.get("api_key").map(String::as_str).unwrap_or("");
        if key == "SUBDL_429_SECRET" {
            return (
                StatusCode::TOO_MANY_REQUESTS,
                [(axum::http::header::RETRY_AFTER, "30")],
                Json(json!({"status": false, "error": "Too many requests for SUBDL_429_SECRET"})),
            )
                .into_response();
        }
        if key == "SUBDL_JSON_AUTH_FAIL" {
            return (
                StatusCode::OK,
                Json(json!({"status": false, "error": "Invalid API key SUBDL_JSON_AUTH_FAIL"})),
            )
                .into_response();
        }
        if key != state.expected_key {
            return (
                StatusCode::UNAUTHORIZED,
                Json(json!({"status": false, "error": format!("Unauthorized api_key={key}")})),
            )
                .into_response();
        }

        // Health probe shortcut
        if params.get("tmdb_id").map(String::as_str) == Some("550") {
            return Json(json!({ "status": true, "subtitles": [] })).into_response();
        }

        assert_eq!(params.get("languages").map(String::as_str), Some("VI,EN"));
        assert_eq!(params.get("type").map(String::as_str), Some("tv"));
        assert_eq!(params.get("season_number").map(String::as_str), Some("1"));
        assert_eq!(params.get("episode_number").map(String::as_str), Some("2"));
        assert_eq!(
            params.get("imdb_id").map(String::as_str),
            Some("tt14452776")
        );

        Json(json!({
            "status": true,
            "subtitles": [
                {
                    "release_name": "The.Bear.S01E02.1080p.WEB.H264-CAKES",
                    "lang": "vietnamese",
                    "language": "VI",
                    "url": "/subtitle/33001-vi.zip",
                    "hi": false,
                    "season": 1,
                    "episode": 2,
                    "download_count": 512
                },
                {
                    "release_name": "The.Bear.S01.COMPLETE.1080p.WEB-DL",
                    "lang": "english",
                    "language": "EN",
                    "url": "/subtitle/33002-en.zip",
                    "hi": false,
                    "season": 1,
                    "episode": 0,
                    "download_count": 1024
                },
                {
                    "release_name": "The.Bear.S01E05.1080p.WEB.H264",
                    "lang": "english",
                    "language": "EN",
                    "url": "/subtitle/wrong-ep.zip",
                    "hi": false,
                    "season": 1,
                    "episode": 5,
                    "download_count": 99
                }
            ]
        }))
        .into_response()
    }

    async fn handle_dl_vi_zip() -> Vec<u8> {
        build_zip(&[(
            "The.Bear.S01E02.vi.srt",
            "1\n00:00:02,000 --> 00:00:05,000\nVâng, thưa bếp trưởng!\n".as_bytes(),
        )])
    }

    async fn handle_dl_signed_zip(
        headers: axum::http::HeaderMap,
        Query(params): Query<HashMap<String, String>>,
    ) -> impl IntoResponse {
        assert_eq!(params.get("token").map(String::as_str), Some("signed123"));
        assert_eq!(
            headers.get("x-api-key").and_then(|v| v.to_str().ok()),
            Some("SUBDL_TOP_SECRET_888")
        );
        build_zip(&[(
            "Signed.vi.srt",
            "1\n00:00:01,000 --> 00:00:03,000\nSigned token preserved!\n".as_bytes(),
        )])
    }

    async fn handle_dl_en_zip() -> Vec<u8> {
        build_zip(&[
            (
                "The.Bear.S01E01.en.srt",
                b"1\n00:00:01,000 --> 00:00:03,000\nEpisode 1 line\n".as_slice(),
            ),
            (
                "The.Bear.S01E02.en.srt",
                b"1\n00:00:02,000 --> 00:00:05,000\nYes, Chef! Hands!\n".as_slice(),
            ),
        ])
    }

    #[test]
    fn default_bases_point_to_subdl_api_and_dl_hosts() {
        let client = SubdlClient::new("", "", Secret::new("KEY")).unwrap();
        assert_eq!(client.api_base().as_str(), "https://api.subdl.com/");
        assert_eq!(client.dl_base().as_str(), "https://dl.subdl.com/");
    }

    #[tokio::test]
    async fn subdl_searches_vi_and_en_and_extracts_zip_archives() {
        let (api_url, dl_url) = spawn_fake_subdl("SUBDL_TOP_SECRET_888").await;
        let client =
            SubdlClient::new(&api_url, &dl_url, Secret::new("SUBDL_TOP_SECRET_888")).unwrap();

        client.health_probe().await.unwrap();

        let mut query = SubtitleQuery::episode("The Bear", 1, 2, Some(136315));
        query.imdb_id = Some("14452776".to_owned());
        let results = client.search(&query).await.unwrap();
        assert_eq!(results.len(), 2, "mismatched episode 5 is filtered out");
        assert_eq!(results[0].language, "vi");
        assert_eq!(results[0].download_id, "/subtitle/33001-vi.zip#S01E02");
        assert_eq!(results[1].language, "en");
        assert_eq!(results[1].download_id, "/subtitle/33002-en.zip#S01E02");

        let vi_payload = client.download(&results[0].download_id).await.unwrap();
        assert_eq!(vi_payload.format, "srt");
        assert!(std::str::from_utf8(&vi_payload.bytes)
            .unwrap()
            .contains("Vâng, thưa bếp trưởng!"));

        let en_payload = client.download(&results[1].download_id).await.unwrap();
        assert_eq!(en_payload.format, "srt");
        assert!(std::str::from_utf8(&en_payload.bytes)
            .unwrap()
            .contains("Yes, Chef! Hands!"));
    }

    #[tokio::test]
    async fn subdl_maps_401_logical_auth_and_429_without_leaking_api_key() {
        let (api_url, dl_url) = spawn_fake_subdl("VALID_KEY").await;

        for secret in ["SUBDL_BAD_SECRET_111", "SUBDL_JSON_AUTH_FAIL"] {
            let client = SubdlClient::new(&api_url, &dl_url, Secret::new(secret)).unwrap();
            let err = client
                .search(&SubtitleQuery::movie("Dune", Some(2021), Some(438631)))
                .await
                .unwrap_err();
            assert_eq!(err.class(), &ErrorClass::Auth);
            assert!(!err.message().contains(secret));
            assert!(!format!("{err:?}").contains(secret));
        }

        let limited = SubdlClient::new(&api_url, &dl_url, Secret::new("SUBDL_429_SECRET")).unwrap();
        let err_429 = limited.health_probe().await.unwrap_err();
        assert_eq!(
            err_429.class(),
            &ErrorClass::RateLimited {
                retry_after: Duration::from_secs(30)
            }
        );
        assert!(!err_429.message().contains("SUBDL_429_SECRET"));
    }

    #[tokio::test]
    async fn subdl_preserves_signed_query_token_sends_key_header_and_maps_download_errors() {
        let (api_url, dl_url) = spawn_fake_subdl("SUBDL_TOP_SECRET_888").await;
        let client =
            SubdlClient::new(&api_url, &dl_url, Secret::new("SUBDL_TOP_SECRET_888")).unwrap();

        let signed = client
            .download("/subtitle/signed.zip?token=signed123")
            .await
            .unwrap();
        assert_eq!(signed.format, "srt");
        assert!(std::str::from_utf8(&signed.bytes)
            .unwrap()
            .contains("Signed token preserved!"));

        let err_404 = client.download("/subtitle/missing-404.zip").await.unwrap_err();
        assert_eq!(err_404.class(), &ErrorClass::NotFound);
        assert!(!err_404.message().contains("SUBDL_TOP_SECRET_888"));

        let err_403 = client
            .download("/subtitle/forbidden-403.zip")
            .await
            .unwrap_err();
        assert_eq!(err_403.class(), &ErrorClass::Auth);
        assert!(!err_403.message().contains("SUBDL_TOP_SECRET_888"));
    }
}
