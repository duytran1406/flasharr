//! Bazarr REST API subtitle adapter (`PLUGIN = "bazarr"`).
//!
//! Connects to an existing Bazarr server (`http://<host>:6767` by default) using
//! the `X-API-KEY` header (never query parameters) to:
//! - probe health via `GET /api/system/status`,
//! - discover matching movies (`GET /api/movies`) or TV episodes
//!   (`GET /api/series` + `GET /api/episodes`),
//! - surface both already-indexed external sidecars and live provider search
//!   results (`GET /api/providers/movies` / `GET /api/providers/episodes`),
//! - fetch normalized UTF-8 `.srt` payloads via `GET /api/subtitles/contents`
//!   (triggering `POST /api/providers/movies` or `/episodes` first when downloading
//!   a live provider candidate).

use std::{collections::HashSet, path::Path, time::Duration};

use flasharr_core::{
    domain::{media::MediaKind, CoreError, ErrorClass},
    ports::Secret,
};
use reqwest::{
    header::{self, HeaderName, HeaderValue},
    Client, Response, Url,
};
use serde::{Deserialize, Deserializer, Serialize};

use crate::common::http::{build_client, transport_error, HttpProfile, RedirectRule};

use super::models::{
    endpoint_url, map_http_error, normalize_imdb_tt, normalize_lang, redact_secret,
    SubtitleCandidate, SubtitlePayload, SubtitleQuery, MAX_SUBTITLE_BYTES, USER_AGENT,
};

/// Stable plugin identifier for Bazarr.
pub const PLUGIN: &str = "bazarr";

/// Default Bazarr HTTP port.
pub const DEFAULT_PORT: u16 = 6767;

const API_KEY_HEADER: &str = "x-api-key";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(45);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
const DOWNLOAD_REF_PREFIX: &str = "bz1:";
const INDEXED_DOWNLOAD_SCORE: u64 = 10_000;

/// Typed Bazarr REST API subtitle client.
#[derive(Clone)]
pub struct BazarrClient {
    base: Url,
    api_key: Secret,
    http: Client,
}

impl BazarrClient {
    /// Builds a client against `base_url` with `api_key`. Performs no network I/O.
    pub fn new(base_url: &str, api_key: Secret) -> Result<Self, CoreError> {
        if api_key.expose().trim().is_empty() {
            return Err(CoreError::auth("Bazarr API key is not set."));
        }
        let base = normalize_base_url(base_url)?;
        let http = build_client(&HttpProfile {
            name: PLUGIN,
            timeout: REQUEST_TIMEOUT,
            connect_timeout: CONNECT_TIMEOUT,
            user_agent: USER_AGENT,
            redirects: RedirectRule::SameOriginOnly,
        })?;
        Ok(Self {
            base,
            api_key,
            http,
        })
    }

    /// Stable provider identifier (`"bazarr"`).
    pub fn id(&self) -> &'static str {
        PLUGIN
    }

    /// Normalized Bazarr base URL (preserving any reverse-proxy path prefix).
    pub fn base(&self) -> &Url {
        &self.base
    }

    /// Verifies connectivity and API key validity via `GET /api/system/status`.
    pub async fn health_probe(&self) -> Result<(), CoreError> {
        let body = self
            .send_get("/api/system/status", &[], "health probe")
            .await?;
        let parsed: BazarrEnvelope<serde_json::Value> = serde_json::from_slice(&body)
            .map_err(|_| CoreError::unavailable("bazarr: malformed system status response"))?;
        if !parsed.data.is_object() {
            return Err(CoreError::unavailable(
                "bazarr: unexpected system status payload",
            ));
        }
        Ok(())
    }

    /// Searches Bazarr for matching movie or TV episode subtitles (indexed sidecars
    /// plus live provider search results).
    pub async fn search(&self, query: &SubtitleQuery) -> Result<Vec<SubtitleCandidate>, CoreError> {
        let is_tv = query.media.kind == MediaKind::Series
            || query.season.is_some()
            || query.episode.is_some();
        if is_tv {
            self.search_episode(query).await
        } else {
            self.search_movie(query).await
        }
    }

    /// Downloads a subtitle referenced by a `bz1:` token returned from [`Self::search`].
    pub async fn download(&self, download_id: &str) -> Result<SubtitlePayload, CoreError> {
        let reference = decode_download_ref(download_id)?;
        match reference {
            BazarrDownloadRef::Indexed { path } => self.fetch_subtitle_contents(&path).await,
            BazarrDownloadRef::ProviderMovie {
                radarr_id,
                language,
                hi,
                forced,
                original_format,
                provider,
                subtitle,
            } => {
                let existing = self.list_movie_external_paths(radarr_id).await;
                let form = vec![
                    ("radarrid", radarr_id.to_string()),
                    ("hi", format_bool_token(hi)),
                    ("forced", format_bool_token(forced)),
                    ("original_format", format_bool_token(original_format)),
                    ("provider", provider),
                    ("subtitle", subtitle),
                ];
                let _ = self
                    .send_post_form("/api/providers/movies", &form, "movie subtitle download")
                    .await?;
                let after = self.fetch_movie_by_id(radarr_id).await?;
                let path = pick_downloaded_path(&after.subtitles, &existing, &language, hi, forced)
                    .ok_or_else(|| {
                        CoreError::unavailable(
                            "bazarr: downloaded movie subtitle was not indexed by Bazarr",
                        )
                    })?;
                self.fetch_subtitle_contents(&path).await
            }
            BazarrDownloadRef::ProviderEpisode {
                series_id,
                episode_id,
                language,
                hi,
                forced,
                original_format,
                provider,
                subtitle,
            } => {
                let existing = self.list_episode_external_paths(episode_id).await;
                let form = vec![
                    ("seriesid", series_id.to_string()),
                    ("episodeid", episode_id.to_string()),
                    ("hi", format_bool_token(hi)),
                    ("forced", format_bool_token(forced)),
                    ("original_format", format_bool_token(original_format)),
                    ("provider", provider),
                    ("subtitle", subtitle),
                ];
                let _ = self
                    .send_post_form(
                        "/api/providers/episodes",
                        &form,
                        "episode subtitle download",
                    )
                    .await?;
                let after = self.fetch_episode_by_id(episode_id).await?;
                let path = pick_downloaded_path(&after.subtitles, &existing, &language, hi, forced)
                    .ok_or_else(|| {
                        CoreError::unavailable(
                            "bazarr: downloaded episode subtitle was not indexed by Bazarr",
                        )
                    })?;
                self.fetch_subtitle_contents(&path).await
            }
        }
    }

    async fn search_movie(
        &self,
        query: &SubtitleQuery,
    ) -> Result<Vec<SubtitleCandidate>, CoreError> {
        let body = self
            .send_get(
                "/api/movies",
                &[("start", "0"), ("length", "-1")],
                "movie list",
            )
            .await?;
        let parsed: BazarrEnvelope<Vec<BazarrMovie>> = serde_json::from_slice(&body)
            .map_err(|_| CoreError::unavailable("bazarr: malformed movies JSON response"))?;
        let Some(movie) = match_movie(&parsed.data, query) else {
            return Ok(Vec::new());
        };

        let wanted_langs = requested_langs(query);
        let fallback_release = default_release_name(
            movie.scene_name.as_deref(),
            movie.path.as_deref(),
            query.release_name.as_deref(),
            &movie.title,
        );
        let mut out = collect_indexed_candidates(
            &movie.subtitles,
            &wanted_langs,
            query.include_hearing_impaired,
            &fallback_release,
        );

        let radarr_id = movie.radarr_id;
        let radarr_id_str = radarr_id.to_string();
        match self
            .send_get(
                "/api/providers/movies",
                &[("radarrid", radarr_id_str.as_str())],
                "movie provider search",
            )
            .await
        {
            Ok(raw) => {
                match serde_json::from_slice::<BazarrEnvelope<Vec<BazarrProviderResult>>>(&raw) {
                    Ok(env) => {
                        out.extend(collect_provider_candidates(
                            env.data,
                            &wanted_langs,
                            query.include_hearing_impaired,
                            &fallback_release,
                            |item| BazarrDownloadRef::ProviderMovie {
                                radarr_id,
                                language: item.language,
                                hi: item.hi,
                                forced: item.forced,
                                original_format: item.original_format,
                                provider: item.provider,
                                subtitle: item.subtitle,
                            },
                        ));
                    }
                    Err(err) => {
                        tracing::warn!(
                            radarr_id,
                            error = %err,
                            "bazarr: failed to parse movie provider search JSON"
                        );
                    }
                }
            }
            Err(err) if should_propagate_provider_error(&err) => return Err(err),
            Err(err) => {
                tracing::debug!(
                    radarr_id,
                    error = %err.message(),
                    "bazarr live movie provider search failed; keeping indexed sidecars"
                );
            }
        }
        Ok(out)
    }

    async fn search_episode(
        &self,
        query: &SubtitleQuery,
    ) -> Result<Vec<SubtitleCandidate>, CoreError> {
        let (Some(season), Some(episode_num)) = (query.season, query.episode) else {
            return Ok(Vec::new());
        };
        let series_body = self
            .send_get(
                "/api/series",
                &[("start", "0"), ("length", "-1")],
                "series list",
            )
            .await?;
        let series_env: BazarrEnvelope<Vec<BazarrSeries>> = serde_json::from_slice(&series_body)
            .map_err(|_| CoreError::unavailable("bazarr: malformed series JSON response"))?;
        let Some(series) = match_series(&series_env.data, query) else {
            return Ok(Vec::new());
        };

        let series_id = series.sonarr_series_id;
        let series_id_str = series_id.to_string();
        let ep_body = self
            .send_get(
                "/api/episodes",
                &[("seriesid[]", series_id_str.as_str())],
                "episode list",
            )
            .await?;
        let ep_env: BazarrEnvelope<Vec<BazarrEpisode>> = serde_json::from_slice(&ep_body)
            .map_err(|_| CoreError::unavailable("bazarr: malformed episodes JSON response"))?;
        let Some(ep) = ep_env
            .data
            .iter()
            .find(|item| item.season == season && item.episode == episode_num)
        else {
            return Ok(Vec::new());
        };

        let wanted_langs = requested_langs(query);
        let fallback_release = default_release_name(
            ep.scene_name.as_deref(),
            ep.path.as_deref(),
            query.release_name.as_deref(),
            &format!("{} S{:02}E{:02}", series.title, season, episode_num),
        );
        let mut out = collect_indexed_candidates(
            &ep.subtitles,
            &wanted_langs,
            query.include_hearing_impaired,
            &fallback_release,
        );

        let episode_id = ep.sonarr_episode_id;
        let episode_id_str = episode_id.to_string();
        match self
            .send_get(
                "/api/providers/episodes",
                &[("episodeid", episode_id_str.as_str())],
                "episode provider search",
            )
            .await
        {
            Ok(raw) => {
                match serde_json::from_slice::<BazarrEnvelope<Vec<BazarrProviderResult>>>(&raw) {
                    Ok(env) => {
                        out.extend(collect_provider_candidates(
                            env.data,
                            &wanted_langs,
                            query.include_hearing_impaired,
                            &fallback_release,
                            |item| BazarrDownloadRef::ProviderEpisode {
                                series_id,
                                episode_id,
                                language: item.language,
                                hi: item.hi,
                                forced: item.forced,
                                original_format: item.original_format,
                                provider: item.provider,
                                subtitle: item.subtitle,
                            },
                        ));
                    }
                    Err(err) => {
                        tracing::warn!(
                            series_id,
                            episode_id,
                            error = %err,
                            "bazarr: failed to parse episode provider search JSON"
                        );
                    }
                }
            }
            Err(err) if should_propagate_provider_error(&err) => return Err(err),
            Err(err) => {
                tracing::debug!(
                    series_id,
                    episode_id,
                    error = %err.message(),
                    "bazarr live episode provider search failed; keeping indexed sidecars"
                );
            }
        }
        Ok(out)
    }

    async fn list_movie_external_paths(&self, radarr_id: i64) -> HashSet<String> {
        match self.fetch_movie_by_id(radarr_id).await {
            Ok(movie) => external_subtitle_paths(&movie.subtitles),
            Err(_) => HashSet::new(),
        }
    }

    async fn list_episode_external_paths(&self, episode_id: i64) -> HashSet<String> {
        match self.fetch_episode_by_id(episode_id).await {
            Ok(episode) => external_subtitle_paths(&episode.subtitles),
            Err(_) => HashSet::new(),
        }
    }

    async fn fetch_movie_by_id(&self, radarr_id: i64) -> Result<BazarrMovie, CoreError> {
        let id_str = radarr_id.to_string();
        let body = self
            .send_get(
                "/api/movies",
                &[("radarrid[]", id_str.as_str())],
                "movie refresh",
            )
            .await?;
        let env: BazarrEnvelope<Vec<BazarrMovie>> = serde_json::from_slice(&body)
            .map_err(|_| CoreError::unavailable("bazarr: malformed movie refresh JSON"))?;
        env.data
            .into_iter()
            .find(|movie| movie.radarr_id == radarr_id)
            .ok_or_else(|| CoreError::not_found("bazarr: movie not found after download"))
    }

    async fn fetch_episode_by_id(&self, episode_id: i64) -> Result<BazarrEpisode, CoreError> {
        let id_str = episode_id.to_string();
        let body = self
            .send_get(
                "/api/episodes",
                &[("episodeid[]", id_str.as_str())],
                "episode refresh",
            )
            .await?;
        let env: BazarrEnvelope<Vec<BazarrEpisode>> = serde_json::from_slice(&body)
            .map_err(|_| CoreError::unavailable("bazarr: malformed episode refresh JSON"))?;
        env.data
            .into_iter()
            .find(|ep| ep.sonarr_episode_id == episode_id)
            .ok_or_else(|| CoreError::not_found("bazarr: episode not found after download"))
    }

    async fn fetch_subtitle_contents(
        &self,
        subtitle_path: &str,
    ) -> Result<SubtitlePayload, CoreError> {
        let trimmed = subtitle_path.trim();
        if trimmed.is_empty() {
            return Err(CoreError::invalid("bazarr: empty subtitle path"));
        }
        let body = self
            .send_get(
                "/api/subtitles/contents",
                &[("subtitlePath", trimmed)],
                "subtitle content fetch",
            )
            .await?;
        let env: BazarrEnvelope<Vec<BazarrSubtitleCue>> = serde_json::from_slice(&body)
            .map_err(|_| CoreError::unavailable("bazarr: malformed subtitle contents JSON"))?;
        let srt = render_cues_to_srt(&env.data)?;
        Ok(SubtitlePayload {
            format: "srt".to_owned(),
            bytes: srt.into_bytes(),
        })
    }

    fn auth_header(&self) -> Result<(HeaderName, HeaderValue), CoreError> {
        let key = self.api_key.expose().trim();
        let value = HeaderValue::from_str(key)
            .map_err(|_| CoreError::auth("Bazarr API key contains invalid header characters."))?;
        Ok((HeaderName::from_static(API_KEY_HEADER), value))
    }

    async fn send_get(
        &self,
        path: &str,
        query: &[(&str, &str)],
        action: &str,
    ) -> Result<Vec<u8>, CoreError> {
        let mut url = endpoint_url(&self.base, PLUGIN, path)?;
        if !query.is_empty() {
            let mut pairs = url.query_pairs_mut();
            for (k, v) in query {
                pairs.append_pair(k, v);
            }
        }
        let (header_name, header_value) = self.auth_header()?;
        let response = self
            .http
            .get(url)
            .header(header_name, header_value)
            .header(header::ACCEPT, "application/json")
            .send()
            .await
            .map_err(|err| transport_error(PLUGIN, action, &err))?;
        self.read_response_bytes(response, action).await
    }

    async fn send_post_form(
        &self,
        path: &str,
        form: &[(&str, String)],
        action: &str,
    ) -> Result<Vec<u8>, CoreError> {
        let url = endpoint_url(&self.base, PLUGIN, path)?;
        let (header_name, header_value) = self.auth_header()?;
        let response = self
            .http
            .post(url)
            .header(header_name, header_value)
            .header(header::ACCEPT, "application/json")
            .form(form)
            .send()
            .await
            .map_err(|err| transport_error(PLUGIN, action, &err))?;
        self.read_response_bytes(response, action).await
    }

    async fn read_response_bytes(
        &self,
        response: Response,
        action: &str,
    ) -> Result<Vec<u8>, CoreError> {
        let status = response.status();
        let headers = response.headers().clone();
        if response
            .content_length()
            .is_some_and(|len| len > MAX_SUBTITLE_BYTES)
        {
            return Err(CoreError::invalid("bazarr: response body exceeds 10 MiB"));
        }
        let bytes = response
            .bytes()
            .await
            .map_err(|err| transport_error(PLUGIN, action, &err))?;
        if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > MAX_SUBTITLE_BYTES {
            return Err(CoreError::invalid("bazarr: response body exceeds 10 MiB"));
        }
        if !status.is_success() {
            let detail = extract_error_detail(&bytes, self.api_key.expose());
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

/// Validates and normalizes a Bazarr base URL, accepting bare hosts/IPs and `IP:port`
/// inputs (defaulting scheme to `http` and port to [`DEFAULT_PORT`] = `6767`) while
/// preserving explicit `http://` / `https://` schemes, ports, and reverse-proxy subpaths.
pub fn normalize_base_url(raw: &str) -> Result<Url, CoreError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(CoreError::invalid("bazarr: base URL must not be empty"));
    }
    if trimmed.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(CoreError::invalid(
            "bazarr: base URL must not contain whitespace",
        ));
    }
    if trimmed.contains('?') || trimmed.contains('#') {
        return Err(CoreError::invalid(
            "bazarr: base URL must not include a query string or fragment",
        ));
    }
    if trimmed.contains('@') {
        return Err(CoreError::invalid(
            "bazarr: base URL must not contain credentials",
        ));
    }

    let has_scheme = trimmed.contains("://");
    if !has_scheme && trimmed.starts_with('/') {
        return Err(CoreError::invalid("bazarr: base URL is missing a host"));
    }

    let candidate = if has_scheme {
        trimmed.to_owned()
    } else {
        format!("http://{trimmed}")
    };
    let mut url =
        Url::parse(&candidate).map_err(|_| CoreError::invalid("bazarr: invalid base URL"))?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err(CoreError::invalid(
            "bazarr: base URL must use http or https",
        ));
    }
    if url.host_str().is_none_or(str::is_empty) {
        return Err(CoreError::invalid("bazarr: base URL is missing a host"));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(CoreError::invalid(
            "bazarr: base URL must not contain credentials",
        ));
    }
    if url.query().is_some() || url.fragment().is_some() {
        return Err(CoreError::invalid(
            "bazarr: base URL must not include a query string or fragment",
        ));
    }
    if url.port() == Some(0) {
        return Err(CoreError::invalid("bazarr: invalid port 0"));
    }
    if !has_scheme && url.port().is_none() {
        url.set_port(Some(DEFAULT_PORT))
            .map_err(|_| CoreError::invalid("bazarr: invalid base URL"))?;
    }

    let trimmed_path = url.path().trim_end_matches('/').to_owned();
    url.set_path(&trimmed_path);
    Ok(url)
}

fn should_propagate_provider_error(err: &CoreError) -> bool {
    matches!(err.class(), ErrorClass::Auth | ErrorClass::RateLimited { .. })
}

fn requested_langs(query: &SubtitleQuery) -> Vec<String> {
    let mut langs = Vec::new();
    for raw in &query.languages {
        if let Some(norm) = normalize_lang(raw) {
            if !langs.contains(&norm) {
                langs.push(norm);
            }
        }
    }
    langs
}

fn collect_indexed_candidates(
    subtitles: &[BazarrIndexedSubtitle],
    wanted_langs: &[String],
    include_hi: bool,
    fallback_release: &str,
) -> Vec<SubtitleCandidate> {
    let mut out = Vec::new();
    for sub in subtitles {
        if sub.embedded_track_id.is_some() {
            continue;
        }
        let Some(path) = sub.path.as_deref().map(str::trim).filter(|s| !s.is_empty()) else {
            continue;
        };
        let Some(language) = sub
            .code2
            .as_deref()
            .and_then(normalize_lang)
            .or_else(|| sub.code3.as_deref().and_then(normalize_lang))
            .or_else(|| sub.name.as_deref().and_then(normalize_lang))
        else {
            continue;
        };
        if !wanted_langs.is_empty() && !wanted_langs.contains(&language) {
            continue;
        }
        if !include_hi && sub.hi {
            continue;
        }
        let release_name = path_stem(path)
            .filter(|s| !s.is_empty())
            .unwrap_or(fallback_release)
            .to_owned();
        let Ok(download_id) = encode_download_ref(&BazarrDownloadRef::Indexed {
            path: path.to_owned(),
        }) else {
            continue;
        };
        out.push(SubtitleCandidate {
            provider: PLUGIN.to_owned(),
            download_id,
            language,
            release_name,
            format: "srt".to_owned(),
            hearing_impaired: sub.hi,
            forced: sub.forced,
            download_count: INDEXED_DOWNLOAD_SCORE,
            hash_matched: true,
        });
    }
    out
}

struct ProviderRefSeed {
    language: String,
    hi: bool,
    forced: bool,
    original_format: bool,
    provider: String,
    subtitle: String,
}

fn collect_provider_candidates<F>(
    items: Vec<BazarrProviderResult>,
    wanted_langs: &[String],
    include_hi: bool,
    fallback_release: &str,
    build_ref: F,
) -> Vec<SubtitleCandidate>
where
    F: Fn(ProviderRefSeed) -> BazarrDownloadRef,
{
    let mut out = Vec::new();
    for item in items {
        let Some(provider_name) = item
            .provider
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        let Some(subtitle_id) = item
            .subtitle
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        let Some(language) = item.language.as_deref().and_then(normalize_lang) else {
            continue;
        };
        if !wanted_langs.is_empty() && !wanted_langs.contains(&language) {
            continue;
        }
        if !include_hi && item.hearing_impaired {
            continue;
        }
        let release_name = item
            .release_info
            .iter()
            .map(|s| s.trim())
            .find(|s| !s.is_empty())
            .unwrap_or(fallback_release)
            .to_owned();
        let download_ref = build_ref(ProviderRefSeed {
            language: language.clone(),
            hi: item.hearing_impaired,
            forced: item.forced,
            original_format: item.original_format,
            provider: provider_name.to_owned(),
            subtitle: subtitle_id.to_owned(),
        });
        let Ok(download_id) = encode_download_ref(&download_ref) else {
            continue;
        };
        let hash_matched = item
            .matches
            .iter()
            .any(|m| m.eq_ignore_ascii_case("hash"));
        let download_count = u64::try_from(item.score.unwrap_or(0).max(0)).unwrap_or(0);
        out.push(SubtitleCandidate {
            provider: PLUGIN.to_owned(),
            download_id,
            language,
            release_name,
            format: "srt".to_owned(),
            hearing_impaired: item.hearing_impaired,
            forced: item.forced,
            download_count,
            hash_matched,
        });
    }
    out
}

fn match_movie<'a>(movies: &'a [BazarrMovie], query: &SubtitleQuery) -> Option<&'a BazarrMovie> {
    if let Some(imdb) = query.effective_imdb_id().and_then(normalize_imdb_tt) {
        if let Some(found) = movies.iter().find(|movie| {
            movie
                .imdb_id
                .as_deref()
                .and_then(normalize_imdb_tt)
                .as_deref()
                == Some(imdb.as_str())
        }) {
            return Some(found);
        }
    }
    if let Some(rel_stem) = query
        .release_name
        .as_deref()
        .and_then(path_stem)
        .filter(|s| !s.is_empty())
    {
        if let Some(found) = movies.iter().find(|movie| {
            movie
                .scene_name
                .as_deref()
                .is_some_and(|s| s.trim().eq_ignore_ascii_case(rel_stem))
                || movie
                    .path
                    .as_deref()
                    .and_then(path_stem)
                    .is_some_and(|s| s.eq_ignore_ascii_case(rel_stem))
        }) {
            return Some(found);
        }
    }
    match_by_title_and_year(
        movies,
        query.effective_title(),
        query.effective_year(),
        |m| (&m.title, m.alternative_titles.as_slice(), m.year),
    )
}

fn match_series<'a>(series: &'a [BazarrSeries], query: &SubtitleQuery) -> Option<&'a BazarrSeries> {
    if let Some(tvdb) = query.media.ids.tvdb.filter(|&id| id > 0) {
        if let Some(found) = series.iter().find(|s| s.tvdb_id == Some(tvdb)) {
            return Some(found);
        }
    }
    if let Some(imdb) = query.effective_imdb_id().and_then(normalize_imdb_tt) {
        if let Some(found) = series.iter().find(|s| {
            s.imdb_id
                .as_deref()
                .and_then(normalize_imdb_tt)
                .as_deref()
                == Some(imdb.as_str())
        }) {
            return Some(found);
        }
    }
    match_by_title_and_year(
        series,
        query.effective_title(),
        query.effective_year(),
        |s| (&s.title, s.alternative_titles.as_slice(), s.year),
    )
}

fn match_by_title_and_year<'a, T, F>(
    items: &'a [T],
    target_title: &str,
    target_year: Option<u16>,
    fields: F,
) -> Option<&'a T>
where
    F: Fn(&T) -> (&str, &[String], Option<u16>),
{
    let needle = fold_title(target_title);
    if needle.is_empty() {
        return None;
    }
    let mut best: Option<(u8, &'a T)> = None;
    for item in items {
        let (title, alt_titles, year) = fields(item);
        let title_matches = fold_title(title) == needle
            || alt_titles.iter().any(|alt| fold_title(alt) == needle);
        if !title_matches {
            continue;
        }
        let rank = match (target_year, year) {
            (Some(want), Some(have)) if want == have => 3,
            (Some(want), Some(have)) if want.abs_diff(have) == 1 => 2,
            (None, _) | (_, None) => 1,
            _ => continue,
        };
        if best.is_none_or(|(score, _)| rank > score) {
            best = Some((rank, item));
        }
    }
    best.map(|(_, item)| item)
}

fn fold_title(raw: &str) -> String {
    let trimmed = strip_trailing_year_suffix(raw.trim());
    trimmed
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric())
        .map(|ch| ch.to_ascii_lowercase())
        .collect()
}

fn strip_trailing_year_suffix(raw: &str) -> &str {
    if let Some(without_paren) = raw.strip_suffix(')') {
        if let Some((prefix, year)) = without_paren.rsplit_once('(') {
            if year.len() == 4 && year.chars().all(|c| c.is_ascii_digit()) {
                let candidate = prefix.trim_end();
                if !candidate.is_empty() {
                    return candidate;
                }
            }
        }
    }
    raw
}

fn path_stem(raw: &str) -> Option<&str> {
    Path::new(raw.trim())
        .file_stem()
        .and_then(|s| s.to_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

fn default_release_name(
    scene_name: Option<&str>,
    file_path: Option<&str>,
    query_release: Option<&str>,
    title_fallback: &str,
) -> String {
    scene_name
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| file_path.and_then(path_stem))
        .or_else(|| query_release.map(str::trim).filter(|s| !s.is_empty()))
        .unwrap_or(title_fallback)
        .to_owned()
}

fn external_subtitle_paths(subtitles: &[BazarrIndexedSubtitle]) -> HashSet<String> {
    subtitles
        .iter()
        .filter(|sub| sub.embedded_track_id.is_none())
        .filter_map(|sub| sub.path.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}

fn pick_downloaded_path(
    subtitles: &[BazarrIndexedSubtitle],
    existing: &HashSet<String>,
    language: &str,
    hi: bool,
    forced: bool,
) -> Option<String> {
    let want_lang = normalize_lang(language);
    let mut best_new: Option<(u8, String)> = None;
    let mut best_any: Option<(u8, String)> = None;

    for sub in subtitles {
        if sub.embedded_track_id.is_some() {
            continue;
        }
        let Some(path) = sub.path.as_deref().map(str::trim).filter(|s| !s.is_empty()) else {
            continue;
        };
        let sub_lang = sub
            .code2
            .as_deref()
            .and_then(normalize_lang)
            .or_else(|| sub.code3.as_deref().and_then(normalize_lang))
            .or_else(|| sub.name.as_deref().and_then(normalize_lang));
        let lang_match = u8::from(want_lang.is_some() && sub_lang == want_lang);
        let flag_score = lang_match * 4 + u8::from(sub.hi == hi) * 2 + u8::from(sub.forced == forced);
        if !existing.contains(path) && best_new.as_ref().is_none_or(|(s, _)| flag_score > *s) {
            best_new = Some((flag_score, path.to_owned()));
        }
        if best_any.as_ref().is_none_or(|(s, _)| flag_score > *s) {
            best_any = Some((flag_score, path.to_owned()));
        }
    }
    best_new.or(best_any).map(|(_, path)| path)
}

fn format_bool_token(value: bool) -> String {
    if value { "True" } else { "False" }.to_owned()
}

fn encode_download_ref(reference: &BazarrDownloadRef) -> Result<String, CoreError> {
    let json = serde_json::to_string(reference)
        .map_err(|_| CoreError::permanent("bazarr: could not encode download reference"))?;
    Ok(format!("{DOWNLOAD_REF_PREFIX}{json}"))
}

fn decode_download_ref(raw: &str) -> Result<BazarrDownloadRef, CoreError> {
    let payload = raw
        .trim()
        .strip_prefix(DOWNLOAD_REF_PREFIX)
        .ok_or_else(|| CoreError::invalid("bazarr: invalid subtitle download reference"))?;
    serde_json::from_str(payload)
        .map_err(|_| CoreError::invalid("bazarr: invalid subtitle download reference"))
}

fn render_cues_to_srt(cues: &[BazarrSubtitleCue]) -> Result<String, CoreError> {
    let mut out = String::new();
    let mut seq = 1usize;
    for cue in cues {
        let content = cue.content.replace("\r\n", "\n").trim_end().to_owned();
        if content.trim().is_empty() {
            continue;
        }
        let idx = cue.index.filter(|&n| n > 0).unwrap_or(seq);
        seq += 1;
        out.push_str(&format!(
            "{idx}\n{} --> {}\n{content}\n\n",
            format_cue_time(&cue.start),
            format_cue_time(&cue.end)
        ));
    }
    if out.is_empty() {
        return Err(CoreError::invalid("bazarr: subtitle file contained no cues"));
    }
    Ok(out)
}

fn format_cue_time(time: &BazarrCueTime) -> String {
    let millis = (time.microseconds / 1000).min(999);
    format!(
        "{:02}:{:02}:{:02},{millis:03}",
        time.hours, time.minutes, time.seconds
    )
}

fn extract_error_detail(bytes: &[u8], secret: &str) -> Option<String> {
    if let Ok(value) = serde_json::from_slice::<serde_json::Value>(bytes) {
        let msg = value
            .get("message")
            .or_else(|| value.get("error"))
            .and_then(|v| v.as_str());
        if let Some(text) = msg {
            return Some(redact_secret(text, Some(secret)));
        }
    }
    let text = std::str::from_utf8(bytes).ok()?.trim();
    if text.is_empty() {
        return None;
    }
    let snippet: String = text.chars().take(160).collect();
    Some(redact_secret(&snippet, Some(secret)))
}

fn deserialize_flexible_bool<'de, D>(deserializer: D) -> Result<bool, D::Error>
where
    D: Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum BoolLike {
        Bool(bool),
        Str(String),
        Num(i64),
        Null,
    }
    let value = Option::<BoolLike>::deserialize(deserializer)?;
    Ok(match value {
        Some(BoolLike::Bool(b)) => b,
        Some(BoolLike::Str(s)) => matches!(
            s.trim().to_ascii_lowercase().as_str(),
            "true" | "1" | "yes"
        ),
        Some(BoolLike::Num(n)) => n != 0,
        Some(BoolLike::Null) | None => false,
    })
}

fn deserialize_null_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    T: Default + Deserialize<'de>,
    D: Deserializer<'de>,
{
    Ok(Option::<T>::deserialize(deserializer)?.unwrap_or_default())
}

fn deserialize_flexible_score<'de, D>(deserializer: D) -> Result<Option<i64>, D::Error>
where
    D: Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum ScoreLike {
        Int(i64),
        Float(f64),
        Str(String),
        Null,
    }
    let value = Option::<ScoreLike>::deserialize(deserializer)?;
    Ok(match value {
        Some(ScoreLike::Int(n)) => Some(n),
        Some(ScoreLike::Float(f)) if f.is_finite() => Some(f.round() as i64),
        Some(ScoreLike::Str(s)) => s
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|f| f.is_finite())
            .map(|f| f.round() as i64),
        _ => None,
    })
}

fn deserialize_flexible_u32<'de, D>(deserializer: D) -> Result<Option<u32>, D::Error>
where
    D: Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum NumLike {
        Int(u32),
        Str(String),
        Null,
    }
    let value = Option::<NumLike>::deserialize(deserializer)?;
    Ok(match value {
        Some(NumLike::Int(n)) if n > 0 => Some(n),
        Some(NumLike::Str(s)) => s.trim().parse::<u32>().ok().filter(|&n| n > 0),
        _ => None,
    })
}

fn deserialize_flexible_year<'de, D>(deserializer: D) -> Result<Option<u16>, D::Error>
where
    D: Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum YearLike {
        Num(u16),
        Str(String),
        Null,
    }
    let value = Option::<YearLike>::deserialize(deserializer)?;
    Ok(match value {
        Some(YearLike::Num(y)) if y > 0 => Some(y),
        Some(YearLike::Str(s)) => s.trim().parse::<u16>().ok().filter(|&y| y > 0),
        _ => None,
    })
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "k", rename_all = "snake_case")]
enum BazarrDownloadRef {
    Indexed {
        path: String,
    },
    ProviderMovie {
        radarr_id: i64,
        language: String,
        hi: bool,
        forced: bool,
        original_format: bool,
        provider: String,
        subtitle: String,
    },
    ProviderEpisode {
        series_id: i64,
        episode_id: i64,
        language: String,
        hi: bool,
        forced: bool,
        original_format: bool,
        provider: String,
        subtitle: String,
    },
}

#[derive(Debug, Deserialize)]
struct BazarrEnvelope<T> {
    data: T,
}

#[derive(Debug, Deserialize)]
struct BazarrMovie {
    #[serde(rename = "radarrId")]
    radarr_id: i64,
    #[serde(rename = "imdbId")]
    imdb_id: Option<String>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    title: String,
    #[serde(default, deserialize_with = "deserialize_flexible_year")]
    year: Option<u16>,
    #[serde(
        default,
        rename = "alternativeTitles",
        deserialize_with = "deserialize_null_default"
    )]
    alternative_titles: Vec<String>,
    path: Option<String>,
    #[serde(rename = "sceneName")]
    scene_name: Option<String>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    subtitles: Vec<BazarrIndexedSubtitle>,
}

#[derive(Debug, Deserialize)]
struct BazarrSeries {
    #[serde(rename = "sonarrSeriesId")]
    sonarr_series_id: i64,
    #[serde(default, rename = "tvdbId", deserialize_with = "deserialize_flexible_u32")]
    tvdb_id: Option<u32>,
    #[serde(rename = "imdbId")]
    imdb_id: Option<String>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    title: String,
    #[serde(default, deserialize_with = "deserialize_flexible_year")]
    year: Option<u16>,
    #[serde(
        default,
        rename = "alternativeTitles",
        deserialize_with = "deserialize_null_default"
    )]
    alternative_titles: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct BazarrEpisode {
    #[serde(rename = "sonarrEpisodeId")]
    sonarr_episode_id: i64,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    season: u32,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    episode: u32,
    path: Option<String>,
    #[serde(rename = "sceneName")]
    scene_name: Option<String>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    subtitles: Vec<BazarrIndexedSubtitle>,
}

#[derive(Debug, Deserialize)]
struct BazarrIndexedSubtitle {
    name: Option<String>,
    code2: Option<String>,
    code3: Option<String>,
    path: Option<String>,
    #[serde(default, deserialize_with = "deserialize_flexible_bool")]
    forced: bool,
    #[serde(default, deserialize_with = "deserialize_flexible_bool")]
    hi: bool,
    embedded_track_id: Option<i64>,
}

#[derive(Debug, Deserialize)]
struct BazarrProviderResult {
    language: Option<String>,
    #[serde(default, deserialize_with = "deserialize_flexible_bool")]
    hearing_impaired: bool,
    #[serde(default, deserialize_with = "deserialize_flexible_bool")]
    forced: bool,
    #[serde(default, deserialize_with = "deserialize_flexible_bool")]
    original_format: bool,
    provider: Option<String>,
    subtitle: Option<String>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    release_info: Vec<String>,
    #[serde(default, deserialize_with = "deserialize_flexible_score")]
    score: Option<i64>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    matches: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct BazarrSubtitleCue {
    index: Option<usize>,
    content: String,
    start: BazarrCueTime,
    end: BazarrCueTime,
}

#[derive(Debug, Deserialize)]
struct BazarrCueTime {
    hours: u64,
    minutes: u64,
    seconds: u64,
    #[serde(default)]
    microseconds: u64,
}

#[cfg(test)]
#[path = "bazarr_tests.rs"]
mod bazarr_tests;
