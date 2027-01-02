//! Authenticated S2S Get-Source & Materialize routes (ADR-0021).
//!
//! - `GET  /api/sources/lookup`
//! - `POST /api/sources/materialize`

use axum::{Json, extract::State};

use crate::http::{
    dto::sources::{
        MaterializeRequestDto, MaterializedSourceDto, SourceLookupQueryDto, SourceLookupResponseDto,
    },
    error::{ApiError, ErrorCode},
    extract::{ApiJson, ApiQuery},
    state::AppState,
};

/// `GET /api/sources/lookup` — resolves ranked local and remote sources.
pub async fn lookup(
    State(state): State<AppState>,
    ApiQuery(query): ApiQuery<SourceLookupQueryDto>,
) -> Result<Json<SourceLookupResponseDto>, ApiError> {
    let svc = state.sources.as_ref().ok_or_else(|| {
        ApiError::new(
            ErrorCode::Unavailable,
            "Source lookup service is not enabled.",
        )
    })?;
    let domain_query = query
        .into_domain()
        .map_err(|msg| ApiError::new(ErrorCode::Invalid, msg))?;
    let res = svc.lookup(domain_query).await?;
    Ok(Json(res.into()))
}

/// `POST /api/sources/materialize` — exchanges an opaque handle for a fresh playback URL.
pub async fn materialize(
    State(state): State<AppState>,
    ApiJson(body): ApiJson<serde_json::Value>,
) -> Result<Json<serde_json::Value>, ApiError> {
    if body.get("video_id").is_some() {
        let request = serde_json::from_value(body).map_err(|_| {
            ApiError::new(ErrorCode::Invalid, "Invalid YouTube materialize request.")
        })?;
        let Json(playback) = super::youtube::materialize(State(state), ApiJson(request)).await?;
        return serde_json::to_value(playback)
            .map(Json)
            .map_err(|_| ApiError::new(ErrorCode::Invalid, "Invalid playback response."));
    }
    let body: MaterializeRequestDto = serde_json::from_value(body)
        .map_err(|_| ApiError::new(ErrorCode::Invalid, "Invalid materialize request."))?;
    let svc = state.sources.as_ref().ok_or_else(|| {
        ApiError::new(
            ErrorCode::Unavailable,
            "Source lookup service is not enabled.",
        )
    })?;
    let res: MaterializedSourceDto = svc.materialize(body.into()).await?.into();
    serde_json::to_value(res)
        .map(Json)
        .map_err(|_| ApiError::new(ErrorCode::Invalid, "Invalid materialize response."))
}
