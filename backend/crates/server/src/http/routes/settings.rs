//! `GET` and `PUT /api/settings/{section}`.
//!
//! Each section is a JSON object; its shape is exported to TypeScript as
//! `<Name>SettingsDto` (`http/dto/settings.rs`). `PUT` replaces the whole
//! section: missing fields take their defaults, unknown fields are refused.

use axum::{extract::State, Json};
use serde_json::Value;

use crate::http::{
    error::ApiError,
    extract::{ApiJson, ApiPath},
    state::AppState,
};

/// The section's current values.
pub async fn get_section(
    State(state): State<AppState>,
    ApiPath(section): ApiPath<String>,
) -> Result<Json<Value>, ApiError> {
    let values = state.config()?.settings.get_json(&section).await?;
    Ok(Json(values))
}

/// Replaces the section and returns the stored values.
pub async fn put_section(
    State(state): State<AppState>,
    ApiPath(section): ApiPath<String>,
    ApiJson(values): ApiJson<Value>,
) -> Result<Json<Value>, ApiError> {
    let saved = state.config()?.settings.set_json(&section, values).await?;
    Ok(Json(saved))
}
