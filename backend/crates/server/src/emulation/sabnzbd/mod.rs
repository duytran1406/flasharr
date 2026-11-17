//! SABnzbd download-client emulation (emulation.md sections 2.7-2.9, M5-4).
//!
//! Routes are mounted at `/sabnzbd` by the server's bootstrap. The mode parameter
//! picks the handler (E46). Authentication is checked against the indexer API key
//! in constant time. Every response is JSON with `{"status": bool, ...}` shape.

pub mod add;
pub mod history;
pub mod params;
pub mod queue;
pub mod status;

#[cfg(test)]
mod tests;

use axum::{
    extract::{Multipart, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::get,
    Json, Router,
};
use serde_json::{json, Value};
use tracing::warn;

use crate::http::state::AppState;

use self::params::SabParams;

/// The live SABnzbd router, mounted at `/sabnzbd` and `/sabnzbd/api`.
///
/// Sonarr and Radarr call `GET` or `POST` with query parameters, and upload the
/// fake NZB as a multipart POST. Any other path under `/sabnzbd` is dispatched
/// by `mode` as a GET would be (E2), so an unknown sub-path never becomes an
/// upload.
pub fn live_router() -> Router<AppState> {
    Router::new()
        .route("/", get(handle).post(handle_post))
        .route("/api", get(handle).post(handle_post))
        .fallback(get(handle))
}

async fn handle_post(
    state: State<AppState>,
    headers: HeaderMap,
    Query(params): Query<SabParams>,
    multipart: Result<Multipart, axum::extract::multipart::MultipartRejection>,
) -> Response {
    if params.mode != "addfile" {
        return match handle(state, headers, Query(params)).await {
            Ok(Json(body)) => Json(body).into_response(),
            Err((status, Json(body))) => (status, Json(body)).into_response(),
        };
    }
    if !check_api_key(&state, &headers, &params).await {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({"status": false, "error": "unauthorized"})),
        )
            .into_response();
    }
    let Ok(multipart) = multipart else {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({"status": false, "error": "addfile requires multipart data"})),
        )
            .into_response();
    };
    match handle_addfile(state, headers, Query(params), multipart).await {
        Ok((status, Json(body))) => (status, Json(body)).into_response(),
        Err((status, Json(body))) => (status, Json(body)).into_response(),
    }
}

/// SABnzbd main handler: dispatches by `mode` (E45-E46).
///
/// GET and POST with query params go here; POST with multipart is addfile.
pub async fn handle(
    state: State<AppState>,
    headers: HeaderMap,
    Query(params): Query<SabParams>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    // Auth: check API key in header or query (E3-E4)
    if !check_api_key(&state, &headers, &params).await {
        return Err((
            StatusCode::UNAUTHORIZED,
            Json(json!({"status": false, "error": "unauthorized"})),
        ));
    }

    dispatch_mode(state, params).await
}

/// addfile handler for multipart POST (E47-E48).
pub async fn handle_addfile(
    state: State<AppState>,
    headers: HeaderMap,
    Query(params): Query<SabParams>,
    multipart: Multipart,
) -> Result<(StatusCode, Json<Value>), (StatusCode, Json<Value>)> {
    if !check_api_key(&state, &headers, &params).await {
        return Err((
            StatusCode::UNAUTHORIZED,
            Json(json!({"status": false, "error": "unauthorized"})),
        ));
    }

    add::add_file(state, params, multipart).await
}

async fn dispatch_mode(
    state: State<AppState>,
    params: SabParams,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    match params.mode.as_str() {
        "addurl" => add::add_url(state, params).await.map(|(_, json)| json),
        "addfile" => Ok(Json(
            json!({"status": false, "error": "addfile mode requires POST with multipart data"}),
        )),
        "queue" | "qstatus" => queue::queue(state).await,
        "fullstatus" => queue::fullstatus(state).await,
        "history" => history::history(state, params).await,
        "version" => Ok(Json(json!({"version": "3.5.0"}))),
        "get_config" => get_config(state).await,
        "pause" => queue::pause(state, params).await,
        "resume" => queue::resume(state, params).await,
        "delete" => queue::delete(state, params).await,
        _ => {
            warn!("Unknown SABnzbd mode: {}", params.mode);
            Ok(Json(json!({
                "status": false,
                "error": "Unknown mode"
            })))
        }
    }
}

/// get_config: settings the client reads (E56 fix: take paths from config).
///
/// `complete_dir` reports the path Sonarr/Radarr see through their remote
/// path mappings, not Flasharr's internal download root (B-EMU-25, A-M5-3).
/// Legacy used `/data/flasharr-download` here.
pub(crate) async fn get_config(
    state: State<AppState>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let config = state.config().map_err(|_| {
        (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({"status": false, "error": "settings unavailable"})),
        )
    })?;
    let _downloads = config
        .settings
        .get::<flasharr_engine::DownloadSettings>()
        .await
        .map_err(|_| {
            (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(json!({"status": false, "error": "settings unavailable"})),
            )
        })?;
    // The path Sonarr/Radarr see through the remote path mapping. Flasharr's
    // internal download root (`/appData/downloads`) is remapped to this.
    // Apply the same remap the history handler uses, so get_config and history
    // agree on the path (B-EMU-25, A-M5-3).
    let complete_dir = super::history::remap_for_arr(&downloads.download_root);
    Ok(Json(json!({
        "config": {
            "version": "3.5.0",
            "paused": false,
            "categories": [
                {"name": "tv", "dir": ""},
                {"name": "movies", "dir": ""},
                {"name": "*", "dir": ""}
            ],
            "misc": {
                "complete_dir": complete_dir,
                "download_dir": complete_dir
            }
        }
    })))
}

/// Checks the API key in constant time (E3-E4, B-SEC-09).
async fn check_api_key(state: &AppState, headers: &HeaderMap, params: &SabParams) -> bool {
    let candidate = headers
        .get("X-Api-Key")
        .and_then(|v| v.to_str().ok())
        .or(params.apikey.as_deref())
        .unwrap_or("");

    let auth_service = match state.auth() {
        Ok(svc) => svc,
        Err(_) => return false,
    };

    auth_service.check_api_key(candidate).await.unwrap_or(false)
}

/// Small context struct holding what handlers need (E56, SabPorts).
///
/// For M5-4, handlers take State<AppState> directly. The wiring for paths and
/// the category config will be added when those are defined.
#[allow(dead_code)]
pub struct SabPorts {
    pub download_dir: String,
    pub complete_dir: String,
}
