//! `/api/dubbing/*` BFF proxy routes to Dubarr V2.
//!
//! Every route sits behind `require_session` (NEVER added to `PUBLIC_ROUTES`).
//! `DUBBING_API_KEY` stays strictly server-side in `SqliteSecretStore` and is
//! never returned, logged, or passed in query strings.

use axum::{
    body::Body,
    extract::State,
    http::{header, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use flasharr_core::app::dubbing::{
    canonical_scope_key, DubbingBinaryResponse, DubbingJsonResponse, DubbingMethod,
};
use serde_json::Value;

use crate::http::{
    dto::dubbing::{
        DubbingBatchesQuery, DubbingBulkQueueRequestDto, DubbingConfigDto, DubbingExportQuery,
        DubbingHandoverContextDto, DubbingJobsQuery, DubbingRefreshQuery,
        DubbingResolveMappingQuery, DubbingRetryJobQuery, DubbingTitleSubtitlesQuery,
        DubbingTitlesQuery, DubbingVoiceRecommendationsQuery, DubbingVoiceSampleQuery,
        DubbingVoicesQuery, ExpandDubbingScopeRequest, SyncRosterRequestDto,
        UpdateDubbingConfigRequest,
    },
    error::ApiError,
    extract::{ApiJson, ApiPath, ApiQuery},
    state::AppState,
};

fn validate_segment(seg: &str, name: &str) -> Result<String, ApiError> {
    let trimmed = seg.trim();
    if trimmed.is_empty()
        || trimmed.len() > 256
        || trimmed.contains("..")
        || trimmed
            .chars()
            .any(|c| matches!(c, '/' | '\\' | '?' | '#' | '%') || c.is_whitespace() || c.is_control())
    {
        return Err(ApiError::bad_request(format!("Invalid {name} segment.")));
    }
    Ok(trimmed.to_owned())
}

fn raw_json_response(res: DubbingBinaryResponse) -> Response {
    let mut response = if matches!(res.status, 502 | 504) {
        let detail = serde_json::from_slice::<Value>(&res.bytes)
            .ok()
            .and_then(|v| extract_upstream_error_detail(&v));
        let message = match detail {
            Some(msg) => format!("Dubarr upstream error (HTTP {}): {msg}", res.status),
            None => format!("Dubarr upstream error (HTTP {}).", res.status),
        };
        (
            StatusCode::FAILED_DEPENDENCY,
            Json(serde_json::json!({
                "error": {
                    "code": "unavailable",
                    "message": message,
                }
            })),
        )
            .into_response()
    } else {
        let status = StatusCode::from_u16(res.status).unwrap_or(StatusCode::FAILED_DEPENDENCY);
        let mut resp = (status, Body::from(res.bytes)).into_response();
        resp.headers_mut().insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/json"),
        );
        resp
    };
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, no-store"),
    );
    response
}

fn json_response(res: DubbingJsonResponse) -> Response {
    let mut response = if matches!(res.status, 502 | 504) {
        let detail = extract_upstream_error_detail(&res.body);
        let message = match detail {
            Some(msg) => format!("Dubarr upstream error (HTTP {}): {msg}", res.status),
            None => format!("Dubarr upstream error (HTTP {}).", res.status),
        };
        (
            StatusCode::FAILED_DEPENDENCY,
            Json(serde_json::json!({
                "error": {
                    "code": "unavailable",
                    "message": message,
                }
            })),
        )
            .into_response()
    } else {
        let status = StatusCode::from_u16(res.status).unwrap_or(StatusCode::FAILED_DEPENDENCY);
        (status, Json(res.body)).into_response()
    };
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, no-store"),
    );
    response
}

fn extract_upstream_error_detail(body: &Value) -> Option<String> {
    let raw = body
        .get("detail")
        .or_else(|| body.get("message"))
        .or_else(|| body.get("error"))
        .or_else(|| body.get("raw"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())?;
    let truncated: String = raw.chars().take(240).collect();
    Some(truncated)
}

fn binary_response(res: DubbingBinaryResponse, fallback_ct: &'static str) -> Response {
    let status = StatusCode::from_u16(res.status).unwrap_or(StatusCode::BAD_GATEWAY);
    let mut response = (status, Body::from(res.bytes)).into_response();
    let headers = response.headers_mut();
    let ct = if res.content_type.trim().is_empty() {
        fallback_ct
    } else {
        res.content_type.trim()
    };
    if let Ok(value) = HeaderValue::from_str(ct) {
        headers.insert(header::CONTENT_TYPE, value);
    }
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, no-store"),
    );
    response
}

fn append_query(path: &str, pairs: Vec<(&str, String)>) -> String {
    if pairs.is_empty() {
        return path.to_owned();
    }
    let query = pairs
        .into_iter()
        .map(|(k, v)| format!("{k}={}", encode_query_value(&v)))
        .collect::<Vec<_>>()
        .join("&");
    format!("{path}?{query}")
}

fn encode_query_value(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

pub async fn get_settings(State(state): State<AppState>) -> Result<Json<DubbingConfigDto>, ApiError> {
    let cfg = state.dubbing()?.get_config().await?;
    Ok(Json(cfg.into()))
}

pub async fn put_settings(
    State(state): State<AppState>,
    ApiJson(req): ApiJson<UpdateDubbingConfigRequest>,
) -> Result<Json<DubbingConfigDto>, ApiError> {
    let saved = state.dubbing()?.update_config(req.into()).await?;
    Ok(Json(saved.into()))
}

pub async fn health(State(state): State<AppState>) -> Result<Response, ApiError> {
    Ok(json_response(state.dubbing()?.verify_connection().await?))
}

pub async fn expand_scope(
    State(state): State<AppState>,
    ApiJson(req): ApiJson<ExpandDubbingScopeRequest>,
) -> Result<Json<DubbingHandoverContextDto>, ApiError> {
    let ctx = state
        .dubbing()?
        .expand_scope(req.scope.into(), &req.scope_ref)
        .await?;
    Ok(Json(ctx.into()))
}

pub async fn voices(
    State(state): State<AppState>,
    ApiQuery(q): ApiQuery<DubbingVoicesQuery>,
) -> Result<Response, ApiError> {
    let mut pairs = Vec::new();
    if let Some(v) = q.provider {
        pairs.push(("provider", v));
    }
    if let Some(v) = q.q {
        pairs.push(("q", v));
    }
    if let Some(v) = q.language {
        pairs.push(("language", v));
    }
    if let Some(v) = q.gender {
        let trimmed = v.trim().to_owned();
        if !trimmed.is_empty() {
            pairs.push(("gender", trimmed));
        }
    }
    if let Some(v) = q.age {
        let trimmed = v.trim().to_owned();
        if !trimmed.is_empty() {
            pairs.push(("age", trimmed));
        }
    }
    if let Some(v) = q.accent {
        let trimmed = v.trim().to_owned();
        if !trimmed.is_empty() {
            pairs.push(("accent", trimmed));
        }
    }
    if let Some(v) = q.style {
        let trimmed = v.trim().to_owned();
        if !trimmed.is_empty() {
            pairs.push(("style", trimmed));
        }
    }
    if let Some(v) = q.page {
        pairs.push(("page", v.to_string()));
    }
    if let Some(v) = q.page_size {
        pairs.push(("page_size", v.to_string()));
    }
    if let Some(v) = q.refresh {
        pairs.push(("refresh", v.to_string()));
    }
    if let Some(v) = q.dry_run {
        pairs.push(("dry_run", v.to_string()));
    }
    let path = append_query("/api/v1/voices", pairs);
    Ok(json_response(
        state.dubbing()?.proxy_json(DubbingMethod::Get, &path, None).await?,
    ))
}

pub async fn voice_sample(
    State(state): State<AppState>,
    ApiPath(voice_id): ApiPath<String>,
    ApiQuery(q): ApiQuery<DubbingVoiceSampleQuery>,
) -> Result<Response, ApiError> {
    let id = validate_segment(&voice_id, "voice_id")?;
    let mut pairs = Vec::new();
    if let Some(v) = q.provider {
        let trimmed = v.trim().to_owned();
        if !trimmed.is_empty() {
            pairs.push(("provider", trimmed));
        }
    }
    let path = append_query(&format!("/api/v1/voices/{id}/sample.mp3"), pairs);
    let res = state.dubbing()?.proxy_bytes(&path).await?;
    Ok(binary_response(res, "audio/mpeg"))
}

pub async fn probe_status(
    State(state): State<AppState>,
    ApiJson(body): ApiJson<Value>,
) -> Result<Response, ApiError> {
    Ok(json_response(
        state
            .dubbing()?
            .proxy_json(DubbingMethod::Post, "/api/v1/probe-status", Some(body))
            .await?,
    ))
}

pub async fn get_roster(
    State(state): State<AppState>,
    ApiPath(scope_key): ApiPath<String>,
) -> Result<Response, ApiError> {
    let key = validate_segment(&scope_key, "scope_key")?;
    let path = format!("/api/v1/rosters/{key}");
    Ok(json_response(
        state.dubbing()?.proxy_json(DubbingMethod::Get, &path, None).await?,
    ))
}

pub async fn put_roster(
    State(state): State<AppState>,
    ApiPath(scope_key): ApiPath<String>,
    ApiJson(body): ApiJson<Value>,
) -> Result<Response, ApiError> {
    let key = validate_segment(&scope_key, "scope_key")?;
    let path = format!("/api/v1/rosters/{key}");
    Ok(json_response(
        state
            .dubbing()?
            .proxy_json(DubbingMethod::Put, &path, Some(body))
            .await?,
    ))
}

pub async fn sync_roster(
    State(state): State<AppState>,
    ApiPath(scope_key): ApiPath<String>,
    ApiJson(req): ApiJson<SyncRosterRequestDto>,
) -> Result<Response, ApiError> {
    let key = validate_segment(&scope_key, "scope_key")?;
    Ok(json_response(
        state.dubbing()?.sync_roster(req.into_core(key)).await?,
    ))
}

pub async fn get_voice_mapping(
    State(state): State<AppState>,
    ApiPath(scope_key): ApiPath<String>,
) -> Result<Response, ApiError> {
    let key = validate_segment(&scope_key, "scope_key")?;
    let path = format!("/api/v1/voice-mappings/{key}");
    Ok(json_response(
        state.dubbing()?.proxy_json(DubbingMethod::Get, &path, None).await?,
    ))
}

pub async fn create_voice_mapping(
    State(state): State<AppState>,
    ApiPath(scope_key): ApiPath<String>,
    ApiJson(body): ApiJson<Value>,
) -> Result<Response, ApiError> {
    let key = validate_segment(&scope_key, "scope_key")?;
    let path = format!("/api/v1/voice-mappings/{key}");
    Ok(json_response(
        state
            .dubbing()?
            .proxy_json(DubbingMethod::Post, &path, Some(body))
            .await?,
    ))
}

pub async fn resolve_voice_mapping(
    State(state): State<AppState>,
    ApiPath(scope_key): ApiPath<String>,
    ApiQuery(q): ApiQuery<DubbingResolveMappingQuery>,
) -> Result<Response, ApiError> {
    let key = validate_segment(&scope_key, "scope_key")?;
    let mut pairs = Vec::new();
    if let Some(v) = q.season_key {
        pairs.push(("season_key", v));
    }
    if let Some(v) = q.episode_key {
        pairs.push(("episode_key", v));
    }
    let path = append_query(&format!("/api/v1/voice-mappings/{key}/resolve"), pairs);
    Ok(json_response(
        state.dubbing()?.proxy_json(DubbingMethod::Get, &path, None).await?,
    ))
}

pub async fn plan_batch(
    State(state): State<AppState>,
    ApiJson(body): ApiJson<Value>,
) -> Result<Response, ApiError> {
    Ok(json_response(state.dubbing()?.plan_batch(body).await?))
}

pub async fn list_batches(
    State(state): State<AppState>,
    ApiQuery(q): ApiQuery<DubbingBatchesQuery>,
) -> Result<Response, ApiError> {
    let mut pairs = Vec::new();
    if let Some(limit) = q.limit {
        pairs.push(("limit", limit.to_string()));
    }
    let path = append_query("/api/v1/batches", pairs);
    Ok(raw_json_response(
        state.dubbing()?.proxy_raw_json(&path).await?,
    ))
}

pub async fn get_batch(
    State(state): State<AppState>,
    ApiPath(batch_id): ApiPath<String>,
) -> Result<Response, ApiError> {
    let id = validate_segment(&batch_id, "batch_id")?;
    let path = format!("/api/v1/batches/{id}");
    Ok(raw_json_response(
        state.dubbing()?.proxy_raw_json(&path).await?,
    ))
}

pub async fn update_batch_casting(
    State(state): State<AppState>,
    ApiPath(batch_id): ApiPath<String>,
    ApiJson(body): ApiJson<Value>,
) -> Result<Response, ApiError> {
    let id = validate_segment(&batch_id, "batch_id")?;
    let path = format!("/api/v1/batches/{id}/casting");
    Ok(json_response(
        state
            .dubbing()?
            .proxy_json(DubbingMethod::Put, &path, Some(body))
            .await?,
    ))
}

pub async fn approve_batch(
    State(state): State<AppState>,
    ApiPath(batch_id): ApiPath<String>,
    body: Option<Json<Value>>,
) -> Result<Response, ApiError> {
    let id = validate_segment(&batch_id, "batch_id")?;
    let path = format!("/api/v1/batches/{id}/approve");
    Ok(json_response(
        state
            .dubbing()?
            .proxy_json(DubbingMethod::Post, &path, body.map(|Json(v)| v))
            .await?,
    ))
}

pub async fn cancel_batch(
    State(state): State<AppState>,
    ApiPath(batch_id): ApiPath<String>,
) -> Result<Response, ApiError> {
    let id = validate_segment(&batch_id, "batch_id")?;
    let path = format!("/api/v1/batches/{id}/cancel");
    Ok(json_response(
        state
            .dubbing()?
            .proxy_json(DubbingMethod::Post, &path, None)
            .await?,
    ))
}

pub async fn pause_batch(
    State(state): State<AppState>,
    ApiPath(batch_id): ApiPath<String>,
) -> Result<Response, ApiError> {
    let id = validate_segment(&batch_id, "batch_id")?;
    let path = format!("/api/v1/batches/{id}/pause");
    Ok(json_response(
        state
            .dubbing()?
            .proxy_json(DubbingMethod::Post, &path, None)
            .await?,
    ))
}

pub async fn resume_batch(
    State(state): State<AppState>,
    ApiPath(batch_id): ApiPath<String>,
) -> Result<Response, ApiError> {
    let id = validate_segment(&batch_id, "batch_id")?;
    let path = format!("/api/v1/batches/{id}/resume");
    Ok(json_response(
        state
            .dubbing()?
            .proxy_json(DubbingMethod::Post, &path, None)
            .await?,
    ))
}

pub async fn reorder_batches(
    State(state): State<AppState>,
    ApiJson(body): ApiJson<Value>,
) -> Result<Response, ApiError> {
    let Some(batch_ids) = body.get("batch_ids").and_then(Value::as_array) else {
        return Err(ApiError::bad_request("batch_ids must be an array of IDs."));
    };
    let clean_ids: Vec<String> = batch_ids
        .iter()
        .map(|v| {
            v.as_str()
                .ok_or_else(|| ApiError::bad_request("batch_ids must contain only strings."))
                .and_then(|s| validate_segment(s, "batch_id"))
        })
        .collect::<Result<_, _>>()?;
    Ok(json_response(
        state
            .dubbing()?
            .proxy_json(
                DubbingMethod::Post,
                "/api/v1/batches/reorder",
                Some(serde_json::json!({ "batch_ids": clean_ids })),
            )
            .await?,
    ))
}

pub async fn reorder_batch_jobs(
    State(state): State<AppState>,
    ApiPath(batch_id): ApiPath<String>,
    ApiJson(body): ApiJson<Value>,
) -> Result<Response, ApiError> {
    let id = validate_segment(&batch_id, "batch_id")?;
    let Some(job_ids) = body.get("job_ids").and_then(Value::as_array) else {
        return Err(ApiError::bad_request("job_ids must be an array of IDs."));
    };
    let clean_ids: Vec<String> = job_ids
        .iter()
        .map(|v| {
            v.as_str()
                .ok_or_else(|| ApiError::bad_request("job_ids must contain only strings."))
                .and_then(|s| validate_segment(s, "job_id"))
        })
        .collect::<Result<_, _>>()?;
    let path = format!("/api/v1/batches/{id}/jobs/reorder");
    Ok(json_response(
        state
            .dubbing()?
            .proxy_json(
                DubbingMethod::Post,
                &path,
                Some(serde_json::json!({ "job_ids": clean_ids })),
            )
            .await?,
    ))
}

pub async fn get_job_cues(
    State(state): State<AppState>,
    ApiPath(job_id): ApiPath<String>,
) -> Result<Response, ApiError> {
    let id = validate_segment(&job_id, "job_id")?;
    let path = format!("/api/v1/jobs/{id}/cues");
    Ok(raw_json_response(
        state.dubbing()?.proxy_raw_json(&path).await?,
    ))
}

pub async fn patch_job_cues(
    State(state): State<AppState>,
    ApiPath(job_id): ApiPath<String>,
    ApiJson(body): ApiJson<Value>,
) -> Result<Response, ApiError> {
    let id = validate_segment(&job_id, "job_id")?;
    let path = format!("/api/v1/jobs/{id}/cues");
    Ok(json_response(
        state
            .dubbing()?
            .proxy_json(DubbingMethod::Patch, &path, Some(body))
            .await?,
    ))
}

pub async fn get_review_items(
    State(state): State<AppState>,
    ApiPath(job_id): ApiPath<String>,
) -> Result<Response, ApiError> {
    let id = validate_segment(&job_id, "job_id")?;
    let path = format!("/api/v1/jobs/{id}/review-items");
    Ok(raw_json_response(
        state.dubbing()?.proxy_raw_json(&path).await?,
    ))
}

pub async fn speaker_audio(
    State(state): State<AppState>,
    ApiPath((job_id, speaker_file)): ApiPath<(String, String)>,
) -> Result<Response, ApiError> {
    let id = validate_segment(&job_id, "job_id")?;
    let file = validate_segment(&speaker_file, "speaker_file")?;
    if !file.ends_with(".mp3") {
        return Err(ApiError::bad_request("Speaker clip must end with .mp3."));
    }
    let path = format!("/api/v1/jobs/{id}/speakers/{file}");
    let res = state.dubbing()?.proxy_bytes(&path).await?;
    Ok(binary_response(res, "audio/mpeg"))
}

pub async fn preview_job(
    State(state): State<AppState>,
    ApiPath(job_id): ApiPath<String>,
    ApiJson(body): ApiJson<Value>,
) -> Result<Response, ApiError> {
    let id = validate_segment(&job_id, "job_id")?;
    let path = format!("/api/v1/jobs/{id}/preview");
    Ok(json_response(
        state
            .dubbing()?
            .proxy_json(DubbingMethod::Post, &path, Some(body))
            .await?,
    ))
}

pub async fn voice_recommendations(
    State(state): State<AppState>,
    ApiPath(job_id): ApiPath<String>,
    ApiQuery(q): ApiQuery<DubbingVoiceRecommendationsQuery>,
) -> Result<Response, ApiError> {
    let id = validate_segment(&job_id, "job_id")?;
    let mut pairs = Vec::new();
    if let Some(v) = q.provider {
        pairs.push(("provider", v));
    }
    if let Some(v) = q.top_k {
        pairs.push(("top_k", v.to_string()));
    }
    if let Some(v) = q.exclude_voice_id {
        pairs.push(("exclude_voice_id", v));
    }
    let path = append_query(&format!("/api/v1/jobs/{id}/voice-recommendations"), pairs);
    Ok(json_response(
        state.dubbing()?.proxy_json(DubbingMethod::Get, &path, None).await?,
    ))
}

pub async fn export_vtt(
    State(state): State<AppState>,
    ApiPath(job_id): ApiPath<String>,
    ApiQuery(q): ApiQuery<DubbingExportQuery>,
) -> Result<Response, ApiError> {
    let id = validate_segment(&job_id, "job_id")?;
    let mut pairs = Vec::new();
    if let Some(v) = q.use_translated {
        pairs.push(("use_translated", v.to_string()));
    }
    let path = append_query(&format!("/api/v1/jobs/{id}/export.vtt"), pairs);
    let res = state.dubbing()?.proxy_bytes(&path).await?;
    Ok(binary_response(res, "text/vtt; charset=utf-8"))
}

pub async fn export_srt(
    State(state): State<AppState>,
    ApiPath(job_id): ApiPath<String>,
    ApiQuery(q): ApiQuery<DubbingExportQuery>,
) -> Result<Response, ApiError> {
    let id = validate_segment(&job_id, "job_id")?;
    let mut pairs = Vec::new();
    if let Some(v) = q.use_translated {
        pairs.push(("use_translated", v.to_string()));
    }
    let path = append_query(&format!("/api/v1/jobs/{id}/export.srt"), pairs);
    let res = state.dubbing()?.proxy_bytes(&path).await?;
    Ok(binary_response(res, "application/x-subrip; charset=utf-8"))
}

pub async fn delete_artifacts(
    State(state): State<AppState>,
    ApiJson(body): ApiJson<Value>,
) -> Result<Response, ApiError> {
    Ok(json_response(
        state
            .dubbing()?
            .proxy_json(DubbingMethod::Delete, "/api/v1/artifacts", Some(body))
            .await?,
    ))
}

pub async fn get_glossary(
    State(state): State<AppState>,
    ApiPath(scope_key): ApiPath<String>,
) -> Result<Response, ApiError> {
    let key = validate_segment(&scope_key, "scope_key")?;
    let path = format!("/api/v1/glossaries/{key}");
    Ok(json_response(
        state.dubbing()?.proxy_json(DubbingMethod::Get, &path, None).await?,
    ))
}

pub async fn put_glossary(
    State(state): State<AppState>,
    ApiPath(scope_key): ApiPath<String>,
    ApiJson(body): ApiJson<Value>,
) -> Result<Response, ApiError> {
    let key = validate_segment(&scope_key, "scope_key")?;
    let path = format!("/api/v1/glossaries/{key}");
    Ok(json_response(
        state
            .dubbing()?
            .proxy_json(DubbingMethod::Put, &path, Some(body))
            .await?,
    ))
}

pub async fn get_casting_profile(
    State(state): State<AppState>,
    ApiPath(scope_key): ApiPath<String>,
) -> Result<Response, ApiError> {
    let key = validate_segment(&scope_key, "scope_key")?;
    let path = format!("/api/v1/casting-profiles/{key}");
    Ok(json_response(
        state.dubbing()?.proxy_json(DubbingMethod::Get, &path, None).await?,
    ))
}

pub async fn put_casting_profile(
    State(state): State<AppState>,
    ApiPath(scope_key): ApiPath<String>,
    ApiJson(body): ApiJson<Value>,
) -> Result<Response, ApiError> {
    let key = validate_segment(&scope_key, "scope_key")?;
    let path = format!("/api/v1/casting-profiles/{key}");
    Ok(json_response(
        state
            .dubbing()?
            .proxy_json(DubbingMethod::Put, &path, Some(body))
            .await?,
    ))
}

pub async fn capabilities(State(state): State<AppState>) -> Result<Response, ApiError> {
    Ok(json_response(
        state
            .dubbing()?
            .proxy_json(DubbingMethod::Get, "/api/v1/capabilities", None)
            .await?,
    ))
}

pub async fn get_runtime_settings(State(state): State<AppState>) -> Result<Response, ApiError> {
    Ok(json_response(
        state
            .dubbing()?
            .proxy_json(DubbingMethod::Get, "/api/v1/settings", None)
            .await?,
    ))
}

pub async fn put_runtime_settings(
    State(state): State<AppState>,
    ApiJson(body): ApiJson<Value>,
) -> Result<Response, ApiError> {
    Ok(json_response(
        state
            .dubbing()?
            .proxy_json(DubbingMethod::Put, "/api/v1/settings", Some(body))
            .await?,
    ))
}

pub async fn list_jobs(
    State(state): State<AppState>,
    ApiQuery(q): ApiQuery<DubbingJobsQuery>,
) -> Result<Response, ApiError> {
    let mut pairs = Vec::new();
    if let Some(status) = q.status {
        let trimmed = status.trim().to_owned();
        if !trimmed.is_empty() {
            pairs.push(("status", trimmed));
        }
    }
    if let Some(batch_id) = q.batch_id {
        let trimmed = batch_id.trim().to_owned();
        if !trimmed.is_empty() {
            pairs.push(("batch_id", trimmed));
        }
    }
    if let Some(job_type) = q.job_type {
        let trimmed = job_type.trim().to_ascii_lowercase();
        if matches!(trimmed.as_str(), "all" | "dub" | "sub") {
            pairs.push(("job_type", trimmed));
        }
    }
    if let Some(limit) = q.limit {
        pairs.push(("limit", limit.to_string()));
    }
    let path = append_query("/api/v1/jobs", pairs);
    Ok(raw_json_response(
        state.dubbing()?.proxy_raw_json(&path).await?,
    ))
}

pub async fn plan_job(
    State(state): State<AppState>,
    ApiJson(body): ApiJson<Value>,
) -> Result<Response, ApiError> {
    Ok(json_response(
        state
            .dubbing()?
            .proxy_json(DubbingMethod::Post, "/api/v1/jobs/plan", Some(body))
            .await?,
    ))
}

pub async fn get_job(
    State(state): State<AppState>,
    ApiPath(job_id): ApiPath<String>,
) -> Result<Response, ApiError> {
    let id = validate_segment(&job_id, "job_id")?;
    let path = format!("/api/v1/jobs/{id}");
    Ok(raw_json_response(
        state.dubbing()?.proxy_raw_json(&path).await?,
    ))
}

pub async fn update_job_casting(
    State(state): State<AppState>,
    ApiPath(job_id): ApiPath<String>,
    ApiJson(body): ApiJson<Value>,
) -> Result<Response, ApiError> {
    let id = validate_segment(&job_id, "job_id")?;
    let path = format!("/api/v1/jobs/{id}/casting");
    Ok(json_response(
        state
            .dubbing()?
            .proxy_json(DubbingMethod::Put, &path, Some(body))
            .await?,
    ))
}

pub async fn approve_job(
    State(state): State<AppState>,
    ApiPath(job_id): ApiPath<String>,
    body: Option<Json<Value>>,
) -> Result<Response, ApiError> {
    let id = validate_segment(&job_id, "job_id")?;
    let path = format!("/api/v1/jobs/{id}/approve");
    Ok(json_response(
        state
            .dubbing()?
            .proxy_json(DubbingMethod::Post, &path, body.map(|Json(v)| v))
            .await?,
    ))
}

pub async fn cancel_job(
    State(state): State<AppState>,
    ApiPath(job_id): ApiPath<String>,
) -> Result<Response, ApiError> {
    let id = validate_segment(&job_id, "job_id")?;
    let path = format!("/api/v1/jobs/{id}/cancel");
    Ok(json_response(
        state
            .dubbing()?
            .proxy_json(DubbingMethod::Post, &path, None)
            .await?,
    ))
}

pub async fn pause_job(
    State(state): State<AppState>,
    ApiPath(job_id): ApiPath<String>,
) -> Result<Response, ApiError> {
    let id = validate_segment(&job_id, "job_id")?;
    let path = format!("/api/v1/jobs/{id}/pause");
    Ok(json_response(
        state
            .dubbing()?
            .proxy_json(DubbingMethod::Post, &path, None)
            .await?,
    ))
}

pub async fn resume_job(
    State(state): State<AppState>,
    ApiPath(job_id): ApiPath<String>,
) -> Result<Response, ApiError> {
    let id = validate_segment(&job_id, "job_id")?;
    let path = format!("/api/v1/jobs/{id}/resume");
    Ok(json_response(
        state
            .dubbing()?
            .proxy_json(DubbingMethod::Post, &path, None)
            .await?,
    ))
}

pub async fn bulk_queue_action(
    State(state): State<AppState>,
    ApiJson(req): ApiJson<DubbingBulkQueueRequestDto>,
) -> Result<Response, ApiError> {
    Ok(json_response(
        state
            .dubbing()?
            .proxy_json(
                DubbingMethod::Post,
                "/api/v1/queue/bulk",
                Some(req.to_upstream_json()),
            )
            .await?,
    ))
}

pub async fn retry_job(
    State(state): State<AppState>,
    ApiPath(job_id): ApiPath<String>,
    ApiQuery(q): ApiQuery<DubbingRetryJobQuery>,
    body: Option<Json<Value>>,
) -> Result<Response, ApiError> {
    let id = validate_segment(&job_id, "job_id")?;
    let mut pairs = Vec::new();
    if let Some(phase) = q.phase {
        let trimmed = phase.trim().to_owned();
        if !trimmed.is_empty() {
            pairs.push(("phase", trimmed));
        }
    }
    if let Some(from_step) = q.from_step {
        let trimmed = from_step.trim().to_owned();
        if !trimmed.is_empty() {
            pairs.push(("from_step", trimmed));
        }
    }
    if let Some(enable_asr) = q.enable_asr {
        pairs.push(("enable_asr", enable_asr.to_string()));
    }
    let path = append_query(&format!("/api/v1/jobs/{id}/retry"), pairs);
    Ok(json_response(
        state
            .dubbing()?
            .proxy_json(DubbingMethod::Post, &path, body.map(|Json(v)| v))
            .await?,
    ))
}

pub async fn reconcile_job_tts(
    State(state): State<AppState>,
    ApiPath(job_id): ApiPath<String>,
    body: Option<Json<Value>>,
) -> Result<Response, ApiError> {
    let id = validate_segment(&job_id, "job_id")?;
    let path = format!("/api/v1/jobs/{id}/reconcile-tts");
    Ok(json_response(
        state
            .dubbing()?
            .proxy_json(DubbingMethod::Post, &path, body.map(|Json(v)| v))
            .await?,
    ))
}

pub async fn delete_job(
    State(state): State<AppState>,
    ApiPath(job_id): ApiPath<String>,
) -> Result<Response, ApiError> {
    let id = validate_segment(&job_id, "job_id")?;
    let path = format!("/api/v1/jobs/{id}");
    Ok(json_response(
        state
            .dubbing()?
            .proxy_json(DubbingMethod::Delete, &path, None)
            .await?,
    ))
}

pub async fn delete_batch(
    State(state): State<AppState>,
    ApiPath(batch_id): ApiPath<String>,
) -> Result<Response, ApiError> {
    let id = validate_segment(&batch_id, "batch_id")?;
    let path = format!("/api/v1/batches/{id}");
    Ok(json_response(
        state
            .dubbing()?
            .proxy_json(DubbingMethod::Delete, &path, None)
            .await?,
    ))
}

pub async fn cue_original_audio(
    State(state): State<AppState>,
    ApiPath((job_id, cue_id)): ApiPath<(String, String)>,
) -> Result<Response, ApiError> {
    let jid = validate_segment(&job_id, "job_id")?;
    let cid = validate_segment(&cue_id, "cue_id")?;
    let path = format!("/api/v1/jobs/{jid}/cues/{cid}/original.wav");
    let res = state.dubbing()?.proxy_bytes(&path).await?;
    Ok(binary_response(res, "audio/wav"))
}

pub async fn cue_dub_audio(
    State(state): State<AppState>,
    ApiPath((job_id, cue_id)): ApiPath<(String, String)>,
) -> Result<Response, ApiError> {
    let jid = validate_segment(&job_id, "job_id")?;
    let cid = validate_segment(&cue_id, "cue_id")?;
    let path = format!("/api/v1/jobs/{jid}/cues/{cid}/dub.wav");
    let res = state.dubbing()?.proxy_bytes(&path).await?;
    Ok(binary_response(res, "audio/wav"))
}

pub async fn resynth_cue(
    State(state): State<AppState>,
    ApiPath((job_id, cue_id)): ApiPath<(String, String)>,
    ApiJson(body): ApiJson<Value>,
) -> Result<Response, ApiError> {
    let jid = validate_segment(&job_id, "job_id")?;
    let cid = validate_segment(&cue_id, "cue_id")?;
    let path = format!("/api/v1/jobs/{jid}/cues/{cid}/resynth");
    Ok(json_response(
        state
            .dubbing()?
            .proxy_json(DubbingMethod::Post, &path, Some(body))
            .await?,
    ))
}

pub async fn list_series_policies(State(state): State<AppState>) -> Result<Response, ApiError> {
    Ok(raw_json_response(
        state
            .dubbing()?
            .proxy_raw_json("/api/v1/series-policies")
            .await?,
    ))
}

pub async fn get_series_policy(
    State(state): State<AppState>,
    ApiPath(scope_key): ApiPath<String>,
) -> Result<Response, ApiError> {
    let key = validate_segment(&scope_key, "scope_key")?;
    let path = format!("/api/v1/series-policies/{key}");
    Ok(raw_json_response(
        state.dubbing()?.proxy_raw_json(&path).await?,
    ))
}

pub async fn put_series_policy(
    State(state): State<AppState>,
    ApiPath(scope_key): ApiPath<String>,
    ApiJson(body): ApiJson<Value>,
) -> Result<Response, ApiError> {
    let key = validate_segment(&scope_key, "scope_key")?;
    let path = format!("/api/v1/series-policies/{key}");
    Ok(json_response(
        state
            .dubbing()?
            .proxy_json(DubbingMethod::Put, &path, Some(body))
            .await?,
    ))
}

pub async fn delete_series_policy(
    State(state): State<AppState>,
    ApiPath(scope_key): ApiPath<String>,
) -> Result<Response, ApiError> {
    let key = validate_segment(&scope_key, "scope_key")?;
    let path = format!("/api/v1/series-policies/{key}");
    Ok(json_response(
        state
            .dubbing()?
            .proxy_json(DubbingMethod::Delete, &path, None)
            .await?,
    ))
}

pub async fn wizard_preflight(
    State(state): State<AppState>,
    ApiJson(body): ApiJson<Value>,
) -> Result<Response, ApiError> {
    Ok(json_response(
        state
            .dubbing()?
            .proxy_json(DubbingMethod::Post, "/api/v1/wizard/preflight", Some(body))
            .await?,
    ))
}

pub async fn wizard_casting(
    State(state): State<AppState>,
    ApiJson(body): ApiJson<Value>,
) -> Result<Response, ApiError> {
    Ok(json_response(
        state
            .dubbing()?
            .proxy_json(DubbingMethod::Post, "/api/v1/wizard/casting", Some(body))
            .await?,
    ))
}

pub async fn wizard_infer_genre(
    State(state): State<AppState>,
    ApiJson(body): ApiJson<Value>,
) -> Result<Response, ApiError> {
    Ok(json_response(
        state
            .dubbing()?
            .proxy_json(DubbingMethod::Post, "/api/v1/wizard/infer-genre", Some(body))
            .await?,
    ))
}

pub async fn patch_job_downstream_options(
    State(state): State<AppState>,
    ApiPath(job_id): ApiPath<String>,
    ApiJson(body): ApiJson<Value>,
) -> Result<Response, ApiError> {
    let id = validate_segment(&job_id, "job_id")?;
    let path = format!("/api/v1/jobs/{id}/downstream-options");
    Ok(json_response(
        state
            .dubbing()?
            .proxy_json(DubbingMethod::Patch, &path, Some(body))
            .await?,
    ))
}

pub async fn patch_batch_pending_options(
    State(state): State<AppState>,
    ApiPath(batch_id): ApiPath<String>,
    ApiJson(body): ApiJson<Value>,
) -> Result<Response, ApiError> {
    let id = validate_segment(&batch_id, "batch_id")?;
    let path = format!("/api/v1/batches/{id}/pending-options");
    Ok(json_response(
        state
            .dubbing()?
            .proxy_json(DubbingMethod::Patch, &path, Some(body))
            .await?,
    ))
}

pub async fn provider_llm_models(
    State(state): State<AppState>,
    ApiQuery(q): ApiQuery<DubbingRefreshQuery>,
) -> Result<Response, ApiError> {
    let mut pairs = Vec::new();
    if let Some(refresh) = q.refresh {
        pairs.push(("refresh", refresh.to_string()));
    }
    let path = append_query("/api/v1/providers/llm/models", pairs);
    Ok(json_response(
        state
            .dubbing()?
            .proxy_json(DubbingMethod::Get, &path, None)
            .await?,
    ))
}

pub async fn provider_llm_test(
    State(state): State<AppState>,
    body: Option<Json<Value>>,
) -> Result<Response, ApiError> {
    Ok(json_response(
        state
            .dubbing()?
            .proxy_json(
                DubbingMethod::Post,
                "/api/v1/providers/llm/test",
                body.map(|Json(v)| v),
            )
            .await?,
    ))
}

pub async fn provider_tts_models(
    State(state): State<AppState>,
    ApiQuery(q): ApiQuery<DubbingRefreshQuery>,
) -> Result<Response, ApiError> {
    let mut pairs = Vec::new();
    if let Some(refresh) = q.refresh {
        pairs.push(("refresh", refresh.to_string()));
    }
    let path = append_query("/api/v1/providers/tts/models", pairs);
    Ok(json_response(
        state
            .dubbing()?
            .proxy_json(DubbingMethod::Get, &path, None)
            .await?,
    ))
}

pub async fn provider_tts_test(
    State(state): State<AppState>,
    body: Option<Json<Value>>,
) -> Result<Response, ApiError> {
    Ok(json_response(
        state
            .dubbing()?
            .proxy_json(
                DubbingMethod::Post,
                "/api/v1/providers/tts/test",
                body.map(|Json(v)| v),
            )
            .await?,
    ))
}

pub async fn get_series_bible(
    State(state): State<AppState>,
    ApiPath(scope_key): ApiPath<String>,
) -> Result<Response, ApiError> {
    let key = validate_segment(&scope_key, "scope_key")?;
    let path = format!("/api/v1/series-bible/{key}");
    Ok(json_response(
        state
            .dubbing()?
            .proxy_json(DubbingMethod::Get, &path, None)
            .await?,
    ))
}

pub async fn put_series_bible(
    State(state): State<AppState>,
    ApiPath(scope_key): ApiPath<String>,
    ApiJson(body): ApiJson<Value>,
) -> Result<Response, ApiError> {
    let key = validate_segment(&scope_key, "scope_key")?;
    let path = format!("/api/v1/series-bible/{key}");
    Ok(json_response(
        state
            .dubbing()?
            .proxy_json(DubbingMethod::Put, &path, Some(body))
            .await?,
    ))
}

pub async fn regenerate_series_bible(
    State(state): State<AppState>,
    ApiPath(scope_key): ApiPath<String>,
    body: Option<Json<Value>>,
) -> Result<Response, ApiError> {
    let key = validate_segment(&scope_key, "scope_key")?;
    let path = format!("/api/v1/series-bible/{key}/regenerate");
    Ok(json_response(
        state
            .dubbing()?
            .proxy_json(DubbingMethod::Post, &path, body.map(|Json(v)| v))
            .await?,
    ))
}

pub async fn list_titles(
    State(state): State<AppState>,
    ApiQuery(q): ApiQuery<DubbingTitlesQuery>,
) -> Result<Response, ApiError> {
    let mut pairs = Vec::new();
    if let Some(v) = q.q {
        let trimmed = v.trim().to_owned();
        if !trimmed.is_empty() {
            pairs.push(("q", trimmed));
        }
    }
    if let Some(v) = q.media_type {
        let trimmed = v.trim().to_ascii_lowercase();
        if !trimmed.is_empty() && trimmed != "all" {
            pairs.push(("media_type", trimmed));
        }
    }
    let path = append_query("/api/v1/titles", pairs);
    Ok(json_response(
        state
            .dubbing()?
            .proxy_json(DubbingMethod::Get, &path, None)
            .await?,
    ))
}

pub async fn get_title(
    State(state): State<AppState>,
    ApiPath(scope_key): ApiPath<String>,
) -> Result<Response, ApiError> {
    let key = validate_segment(&scope_key, "scope_key")?;
    let path = format!("/api/v1/titles/{key}");
    Ok(json_response(
        state
            .dubbing()?
            .proxy_json(DubbingMethod::Get, &path, None)
            .await?,
    ))
}

pub async fn put_title(
    State(state): State<AppState>,
    ApiPath(scope_key): ApiPath<String>,
    ApiJson(body): ApiJson<Value>,
) -> Result<Response, ApiError> {
    let key = validate_segment(&scope_key, "scope_key")?;
    let path = format!("/api/v1/titles/{key}");
    Ok(json_response(
        state
            .dubbing()?
            .proxy_json(DubbingMethod::Put, &path, Some(body))
            .await?,
    ))
}

pub async fn initialize_title(
    State(state): State<AppState>,
    ApiJson(mut body): ApiJson<Value>,
) -> Result<Response, ApiError> {
    if let Some(obj) = body.as_object_mut() {
        let needs_scope = obj
            .get("scope_key")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("")
            .is_empty();
        if needs_scope {
            let media_type = obj
                .get("media_type")
                .and_then(Value::as_str)
                .unwrap_or("");
            let tmdb_id = obj.get("tmdb_id").and_then(Value::as_i64);
            if let Some(key) = canonical_scope_key(media_type, tmdb_id) {
                obj.insert("scope_key".to_owned(), Value::String(key));
            }
        }
    }
    Ok(json_response(
        state
            .dubbing()?
            .proxy_json(DubbingMethod::Post, "/api/v1/titles/initialize", Some(body))
            .await?,
    ))
}

pub async fn remix_job(
    State(state): State<AppState>,
    ApiPath(job_id): ApiPath<String>,
    body: Option<Json<Value>>,
) -> Result<Response, ApiError> {
    let id = validate_segment(&job_id, "job_id")?;
    let path = format!("/api/v1/jobs/{id}/remix");
    Ok(json_response(
        state
            .dubbing()?
            .proxy_json(DubbingMethod::Post, &path, body.map(|Json(v)| v))
            .await?,
    ))
}

pub async fn evolve_title(
    State(state): State<AppState>,
    ApiPath(scope_key): ApiPath<String>,
    body: Option<Json<Value>>,
) -> Result<Response, ApiError> {
    let key = validate_segment(&scope_key, "scope_key")?;
    let path = format!("/api/v1/titles/{key}/evolve");
    Ok(json_response(
        state
            .dubbing()?
            .proxy_json(DubbingMethod::Post, &path, body.map(|Json(v)| v))
            .await?,
    ))
}

pub async fn list_title_subtitles(
    State(state): State<AppState>,
    ApiPath(scope_key): ApiPath<String>,
    ApiQuery(q): ApiQuery<DubbingTitleSubtitlesQuery>,
) -> Result<Response, ApiError> {
    let key = validate_segment(&scope_key, "scope_key")?;
    let mut pairs = Vec::new();
    if let Some(lang) = q.lang {
        let trimmed = lang.trim().to_owned();
        if !trimmed.is_empty() {
            pairs.push(("lang", trimmed));
        }
    }
    if let Some(origin) = q.origin {
        let trimmed = origin.trim().to_owned();
        if !trimmed.is_empty() {
            pairs.push(("origin", trimmed));
        }
    }
    let path = append_query(&format!("/api/v1/titles/{key}/subtitles"), pairs);
    Ok(json_response(
        state
            .dubbing()?
            .proxy_json(DubbingMethod::Get, &path, None)
            .await?,
    ))
}

pub async fn approve_title_subtitle(
    State(state): State<AppState>,
    ApiPath((scope_key, entry_id)): ApiPath<(String, u64)>,
    ApiJson(body): ApiJson<Value>,
) -> Result<Response, ApiError> {
    let key = validate_segment(&scope_key, "scope_key")?;
    let path = format!("/api/v1/titles/{key}/subtitles/{entry_id}/approve");
    Ok(json_response(
        state
            .dubbing()?
            .proxy_json(DubbingMethod::Patch, &path, Some(body))
            .await?,
    ))
}

pub async fn job_archived_vi_srt(
    State(state): State<AppState>,
    ApiPath(job_id): ApiPath<String>,
) -> Result<Response, ApiError> {
    let id = validate_segment(&job_id, "job_id")?;
    let path = format!("/api/v1/jobs/{id}/subtitles/vi.srt");
    let res = state.dubbing()?.proxy_bytes(&path).await?;
    Ok(binary_response(res, "application/x-subrip; charset=utf-8"))
}

pub async fn generate_subtitles(
    State(state): State<AppState>,
    ApiJson(body): ApiJson<Value>,
) -> Result<Response, ApiError> {
    Ok(json_response(
        state
            .dubbing()?
            .proxy_json(DubbingMethod::Post, "/api/v1/subtitles/generate", Some(body))
            .await?,
    ))
}

#[cfg(test)]
#[path = "dubbing_tests.rs"]
mod tests;
