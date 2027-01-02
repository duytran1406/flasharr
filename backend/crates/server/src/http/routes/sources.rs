//! Authenticated S2S Get-Source & Materialize routes (ADR-0021).
//!
//! - `GET  /api/sources/lookup`
//! - `POST /api/sources/materialize`

use axum::{extract::State, Json};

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
    ApiJson(body): ApiJson<MaterializeRequestDto>,
) -> Result<Json<MaterializedSourceDto>, ApiError> {
    let svc = state.sources.as_ref().ok_or_else(|| {
        ApiError::new(
            ErrorCode::Unavailable,
            "Source lookup service is not enabled.",
        )
    })?;
    let res = svc.materialize(body.into()).await?;
    Ok(Json(res.into()))
}
