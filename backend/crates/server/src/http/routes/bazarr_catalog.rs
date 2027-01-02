//! Read-only Sonarr/Radarr REST subset consumed by Bazarr's scheduled sync.

use std::collections::HashMap;

use axum::{
    extract::{Request, State},
    http::{header, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
    Extension, Json,
};
use flasharr_core::{
    app::{
        auth::constant_time_eq,
        embedded_arr::{
            real_external_id, CatalogEpisode, CatalogFile, CatalogMediaKind, CatalogMovie,
            CatalogSeries, EmbeddedCatalogStore,
        },
    },
    domain::{media_probe::MediaProbeReport, CoreError},
    ports::{IdGenerator, LibraryKind, Secret, SubtitleLang},
};
use serde::Deserialize;
use serde_json::{json, Value};

use super::{auth::require_admin, entry, RouteEntry, Verb};
use crate::{
    bootstrap::system::RandomIds,
    http::{
        auth_layer::SessionUser,
        dto::auth::ApiKeyResponse,
        error::ApiError,
        extract::{ApiPath, ApiQuery},
        proxy_auth::extract_api_key_header,
        state::AppState,
    },
};

const KEY_SCOPE: &str = "bazarr-catalog";
const KEY_NAME: &str = "read-token";

/// Only the registered GET routes under these two bases use the scoped key.
pub(crate) fn is_catalog_path(path: &str) -> bool {
    path.starts_with("/api/arr/sonarr/api/") || path.starts_with("/api/arr/radarr/api/")
}

pub(super) fn routes() -> Vec<RouteEntry> {
    use Verb::{Delete, Get, Post};
    vec![
        entry(Post, "/api/arr/bazarr/key", rotate_key),
        entry(Delete, "/api/arr/bazarr/key", revoke_key),
        entry(Get, "/api/arr/sonarr/api/system/status", sonarr_status),
        entry(Get, "/api/arr/sonarr/api/v3/system/status", sonarr_status),
        entry(Get, "/api/arr/sonarr/api/v3/series", series),
        entry(Get, "/api/arr/sonarr/api/v3/series/", series),
        entry(Get, "/api/arr/sonarr/api/v3/series/:id", one_series),
        entry(Get, "/api/arr/sonarr/api/v3/episode", episodes),
        entry(Get, "/api/arr/sonarr/api/v3/episode/:id", one_episode),
        entry(Get, "/api/arr/sonarr/api/v3/episodeFile", episode_files),
        entry(Get, "/api/arr/sonarr/api/v3/episodeFile/:id", episode_file),
        entry(Get, "/api/arr/sonarr/api/v3/history", grab_history),
        entry(Get, "/api/arr/sonarr/api/v3/rootfolder", sonarr_roots),
        entry(Get, "/api/arr/sonarr/api/v3/tag", tags),
        entry(Get, "/api/arr/radarr/api/system/status", radarr_status),
        entry(Get, "/api/arr/radarr/api/v3/system/status", radarr_status),
        entry(Get, "/api/arr/radarr/api/v3/movie", movies),
        entry(Get, "/api/arr/radarr/api/v3/movie/:id", one_movie),
        entry(Get, "/api/arr/radarr/api/v3/history", grab_history),
        entry(Get, "/api/arr/radarr/api/v3/rootfolder", radarr_roots),
        entry(Get, "/api/arr/radarr/api/v3/tag", tags),
        entry(Get, "/api/arr/radarr/api/v3/qualityprofile", movie_profiles),
    ]
}

pub(crate) async fn require_catalog_key(
    State(state): State<AppState>,
    request: Request,
    next: Next,
) -> Response {
    if !state.proxy_auth.auth_mode().accepts_api_key() {
        return ApiError::session_required().into_response();
    }
    // Bazarr sends `apikey` in the query. Never accept the administrative API key
    // here or pass this read token to the general session middleware.
    let candidate = extract_api_key_header(request.headers()).or_else(|| {
        let mut keys = request
            .uri()
            .query()?
            .split('&')
            .filter_map(|pair| pair.split_once('='))
            .filter_map(|(name, value)| (name == "apikey").then_some(value));
        let key = keys.next()?;
        keys.next().is_none().then_some(key)
    });
    let Some(candidate) =
        candidate.filter(|key| key.len() == 32 && key.bytes().all(|byte| byte.is_ascii_hexdigit()))
    else {
        return ApiError::session_required().into_response();
    };
    let Ok(config) = state.config() else {
        return ApiError::session_required().into_response();
    };
    match config.secrets.get(KEY_SCOPE, KEY_NAME).await {
        Ok(Some(key)) if constant_time_eq(key.expose().as_bytes(), candidate.as_bytes()) => {
            let mut response = next.run(request).await;
            response.headers_mut().insert(
                header::CACHE_CONTROL,
                header::HeaderValue::from_static("no-store"),
            );
            response
        }
        Ok(_) => ApiError::session_required().into_response(),
        Err(error) => ApiError::from(error).into_response(),
    }
}

async fn rotate_key(
    State(state): State<AppState>,
    Extension(user): Extension<SessionUser>,
) -> Result<impl IntoResponse, ApiError> {
    require_admin(&user)?;
    let key = RandomIds.new_id();
    state
        .config()?
        .secrets
        .put(KEY_SCOPE, KEY_NAME, &Secret::new(key.clone()))
        .await?;
    Ok((
        [(header::CACHE_CONTROL, "no-store")],
        Json(ApiKeyResponse { api_key: key }),
    ))
}

async fn revoke_key(
    State(state): State<AppState>,
    Extension(user): Extension<SessionUser>,
) -> Result<StatusCode, ApiError> {
    require_admin(&user)?;
    state.config()?.secrets.delete(KEY_SCOPE, KEY_NAME).await?;
    Ok(StatusCode::NO_CONTENT)
}

fn status(state: &AppState, name: &str, version: &str) -> Result<Json<Value>, ApiError> {
    state.embedded_library()?;
    Ok(Json(
        json!({"instanceName": name, "version": version, "flasharrVersion": env!("CARGO_PKG_VERSION")}),
    ))
}

async fn sonarr_status(State(state): State<AppState>) -> Result<Json<Value>, ApiError> {
    // Bazarr uses this threshold for inline `episodeFile` support.
    status(&state, "Flasharr Sonarr-lite", "4.0.9.2421")
}

async fn radarr_status(State(state): State<AppState>) -> Result<Json<Value>, ApiError> {
    status(&state, "Flasharr Radarr-lite", "4.0.0.0")
}

async fn grab_history(State(state): State<AppState>) -> Result<Json<Value>, ApiError> {
    state.embedded_library()?;
    // ponytail: Bazarr only uses records[].data.nzbInfoUrl, which Flasharr does
    // not store. Expose real records only if that provenance is persisted.
    Ok(Json(
        json!({"page": 1, "pageSize": 10, "totalRecords": 0, "records": []}),
    ))
}

async fn series(State(state): State<AppState>) -> Result<Json<Vec<Value>>, ApiError> {
    let repo = state.embedded_library()?;
    let (rows, tags) = tokio::try_join!(repo.list_series(), tag_ids(repo.as_ref()))?;
    Ok(Json(
        rows.into_iter().map(|row| series_row(row, &tags)).collect(),
    ))
}

async fn one_series(
    State(state): State<AppState>,
    ApiPath(id): ApiPath<i64>,
) -> Result<Json<Value>, ApiError> {
    let repo = state.embedded_library()?;
    let (row, tags) = tokio::try_join!(repo.get_series(id), tag_ids(repo.as_ref()))?;
    Ok(Json(series_row(
        row.ok_or_else(|| ApiError::not_found("Series not found."))?,
        &tags,
    )))
}

fn series_row(row: CatalogSeries, tags: &HashMap<String, i64>) -> Value {
    json!({
        "id": row.id, "title": row.title, "sortTitle": row.title_folded,
        "originalTitle": row.original_title, "alternateTitles": alternate_titles(row.aliases),
        "tvdbId": real_external_id(Some(row.tvdb_id)).unwrap_or(0),
        "tmdbId": real_external_id(row.tmdb_id), "imdbId": row.imdb_id,
        "path": row.folder_path, "year": row.year.unwrap_or(0),
        "seriesType": row.series_type, "ended": row.status == "ended", "overview": row.overview.unwrap_or_default(),
        "monitored": row.monitored, "qualityProfileId": row.quality_profile_id,
        "images": [], "tags": title_tags(&row.tags, tags),
    })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SeriesQuery {
    series_id: i64,
}

async fn episodes(
    State(state): State<AppState>,
    ApiQuery(query): ApiQuery<SeriesQuery>,
) -> Result<Json<Vec<Value>>, ApiError> {
    let rows = state
        .embedded_library()?
        .episodes_with_files(query.series_id)
        .await?;
    Ok(Json(
        rows.into_iter()
            .map(|(episode, file)| episode_row(episode, file.as_ref()))
            .collect(),
    ))
}

async fn one_episode(
    State(state): State<AppState>,
    ApiPath(id): ApiPath<i64>,
) -> Result<Json<Value>, ApiError> {
    let (episode, file) = state
        .embedded_library()?
        .episode_with_file(id)
        .await?
        .ok_or_else(|| ApiError::not_found("Episode not found."))?;
    Ok(Json(episode_row(episode, file.as_ref())))
}

fn episode_row(episode: CatalogEpisode, file: Option<&CatalogFile>) -> Value {
    let mut row = json!({
        "id": episode.id, "seriesId": episode.series_id, "title": episode.title,
        "seasonNumber": episode.season_number, "episodeNumber": episode.episode_number,
        "absoluteEpisodeNumber": episode.absolute_number, "airDateUtc": episode.air_date_utc,
        "monitored": episode.monitored, "hasFile": file.is_some(), "episodeFileId": file.map_or(0, |file| file.id),
    });
    if let Some(file) = file {
        row["episodeFile"] = file_row(file);
    }
    row
}

async fn episode_files(
    State(state): State<AppState>,
    ApiQuery(query): ApiQuery<SeriesQuery>,
) -> Result<Json<Vec<Value>>, ApiError> {
    let files = state
        .embedded_library()?
        .list_files_for_series(query.series_id)
        .await?;
    Ok(Json(files.iter().map(file_row).collect()))
}

async fn episode_file(
    State(state): State<AppState>,
    ApiPath(id): ApiPath<i64>,
) -> Result<Json<Value>, ApiError> {
    let file = state
        .embedded_library()?
        .get_file(id)
        .await?
        .filter(|file| file.kind == CatalogMediaKind::Episode)
        .ok_or_else(|| ApiError::not_found("Episode file not found."))?;
    Ok(Json(file_row(&file)))
}

async fn movies(State(state): State<AppState>) -> Result<Json<Vec<Value>>, ApiError> {
    let repo = state.embedded_library()?;
    let (rows, tags) = tokio::try_join!(repo.movies_with_files(None), tag_ids(repo.as_ref()))?;
    Ok(Json(
        rows.into_iter()
            .filter_map(|(row, file)| movie_row(row, file.as_ref(), &tags))
            .collect(),
    ))
}

async fn one_movie(
    State(state): State<AppState>,
    ApiPath(id): ApiPath<i64>,
) -> Result<Json<Value>, ApiError> {
    let repo = state.embedded_library()?;
    let (mut rows, tags) =
        tokio::try_join!(repo.movies_with_files(Some(id)), tag_ids(repo.as_ref()))?;
    rows.pop()
        .and_then(|(row, file)| movie_row(row, file.as_ref(), &tags))
        .map(Json)
        .ok_or_else(|| ApiError::not_found("Movie not found."))
}

fn movie_row(
    row: CatalogMovie,
    file: Option<&CatalogFile>,
    tags: &HashMap<String, i64>,
) -> Option<Value> {
    // Bazarr requires unique real TMDB IDs for movies, including those synced without a file.
    let tmdb_id = real_external_id(Some(row.tmdb_id))?;
    let mut result = json!({
        "id": row.id, "title": row.title, "sortTitle": row.title_folded,
        "originalTitle": row.original_title, "alternateTitles": alternate_titles(row.aliases),
        "tmdbId": tmdb_id, "imdbId": row.imdb_id, "year": row.year.unwrap_or(0),
        "path": row.folder_path, "overview": row.overview.unwrap_or_default(),
        "monitored": row.monitored, "qualityProfileId": row.quality_profile_id,
        "images": [], "tags": title_tags(&row.tags, tags), "hasFile": file.is_some(),
        "movieFileId": file.map_or(0, |file| file.id),
    });
    if let Some(file) = file {
        result["movieFile"] = file_row(file);
    }
    Some(result)
}

fn file_row(file: &CatalogFile) -> Value {
    let resolution = file
        .resolution
        .as_deref()
        .and_then(|value| value.trim_end_matches('p').parse::<u32>().ok());
    let mut row = json!({
        "id": file.id, "path": file.absolute_path, "relativePath": file.relative_path, "size": file.size_bytes,
        "quality": {"quality": {"name": file.quality_name.replace("WEB-DL-", "WEBDL-"), "resolution": resolution.unwrap_or(0)}},
    });
    if let Some(scene) = &file.original_release {
        row["sceneName"] = json!(scene);
    }
    // Release tags can describe subtitle languages, not audio. Only use probed audio tracks.
    if let Ok(probe) = serde_json::from_str::<MediaProbeReport>(&file.probed_json) {
        let languages: Vec<_> = probe
            .audio_tracks
            .iter()
            .filter_map(|track| SubtitleLang::parse(track.language.as_deref()?))
            .map(|lang| json!({"name": lang.display_name()}))
            .collect();
        if !languages.is_empty() {
            row["languages"] = json!(languages);
        }
    }
    let mut media_info = serde_json::Map::new();
    if let Some(codec) = &file.video_codec {
        media_info.insert("videoCodec".to_owned(), json!(codec));
    }
    if let Some(codec) = &file.audio_codec {
        media_info.insert("audioCodec".to_owned(), json!(codec));
    }
    if !media_info.is_empty() {
        row["mediaInfo"] = Value::Object(media_info);
    }
    row
}

fn alternate_titles(aliases: Vec<String>) -> Vec<Value> {
    aliases
        .into_iter()
        .map(|title| json!({"title": title}))
        .collect()
}

async fn tag_ids(repo: &dyn EmbeddedCatalogStore) -> Result<HashMap<String, i64>, CoreError> {
    Ok(repo
        .list_tags()
        .await?
        .into_iter()
        .map(|tag| (tag.label.to_ascii_lowercase(), tag.id))
        .collect())
}

fn title_tags(labels: &[String], tags: &HashMap<String, i64>) -> Vec<i64> {
    labels
        .iter()
        .filter_map(|label| tags.get(&label.to_ascii_lowercase()).copied())
        .collect()
}

async fn tags(State(state): State<AppState>) -> Result<Json<Vec<Value>>, ApiError> {
    Ok(Json(
        state
            .embedded_library()?
            .list_tags()
            .await?
            .into_iter()
            .map(|tag| json!({"id": tag.id, "label": tag.label}))
            .collect(),
    ))
}

async fn roots(state: AppState, kind: LibraryKind) -> Result<Json<Vec<Value>>, ApiError> {
    let repo: &dyn EmbeddedCatalogStore = state.embedded_library()?.as_ref();
    Ok(Json(
        repo.list_root_folders(kind)
            .await?
            .into_iter()
            .map(|root| json!({"id": root.id, "path": root.path}))
            .collect(),
    ))
}

async fn sonarr_roots(State(state): State<AppState>) -> Result<Json<Vec<Value>>, ApiError> {
    roots(state, LibraryKind::Sonarr).await
}

async fn radarr_roots(State(state): State<AppState>) -> Result<Json<Vec<Value>>, ApiError> {
    roots(state, LibraryKind::Radarr).await
}

async fn movie_profiles(State(state): State<AppState>) -> Result<Json<Vec<Value>>, ApiError> {
    let repo: &dyn EmbeddedCatalogStore = state.embedded_library()?.as_ref();
    Ok(Json(
        repo.list_quality_profiles(LibraryKind::Radarr)
            .await?
            .into_iter()
            .map(|profile| json!({"id": profile.id, "name": profile.name}))
            .collect(),
    ))
}
