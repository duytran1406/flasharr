//! Plugin types, configured instances and health (`adr/0007`).
//!
//! - `GET /api/plugins`: plugin types with their settings form.
//! - `GET`, `POST /api/plugin-instances`; `GET`, `PUT`, `DELETE /api/plugin-instances/{id}`.
//! - `POST /api/plugin-instances/{id}/test`: run one health check now.
//! - `POST /api/plugins/{plugin}/test`: check settings that are not saved yet.
//! - `GET /api/providers/status`: every instance with its last check. The
//!   checks run on the server on a schedule; this only reads their results.

use axum::{extract::State, http::StatusCode, Json};
use flasharr_core::app::plugins::InstanceInput;

use crate::http::{
    dto::plugins::{
        CreatePluginInstance, HealthCheckDto, PluginDto, PluginInstanceDto, ProviderStatusDto,
        TestPluginSettings, UpdatePluginInstance,
    },
    error::ApiError,
    extract::{ApiJson, ApiPath},
    state::AppState,
};

/// Every plugin type of this build.
pub async fn list_plugins(State(state): State<AppState>) -> Result<Json<Vec<PluginDto>>, ApiError> {
    let registry = state.config()?.plugins.registry();
    Ok(Json(registry.descriptors().map(PluginDto::from).collect()))
}

/// Every configured instance.
pub async fn list_instances(
    State(state): State<AppState>,
) -> Result<Json<Vec<PluginInstanceDto>>, ApiError> {
    let views = state.config()?.plugins.list().await?;
    Ok(Json(
        views.into_iter().map(PluginInstanceDto::from).collect(),
    ))
}

/// Creates an instance.
pub async fn create_instance(
    State(state): State<AppState>,
    ApiJson(body): ApiJson<CreatePluginInstance>,
) -> Result<(StatusCode, Json<PluginInstanceDto>), ApiError> {
    let input = InstanceInput {
        name: body.name,
        enabled: body.enabled,
        settings: body.settings,
        secrets: body.secrets,
    };
    let view = state.config()?.plugins.create(&body.plugin, input).await?;
    Ok((StatusCode::CREATED, Json(view.into())))
}

/// One instance.
pub async fn get_instance(
    State(state): State<AppState>,
    ApiPath(id): ApiPath<String>,
) -> Result<Json<PluginInstanceDto>, ApiError> {
    let view = state.config()?.plugins.get(&id).await?;
    Ok(Json(view.into()))
}

/// Replaces an instance's name, enabled flag and settings; changes the secrets it names.
pub async fn update_instance(
    State(state): State<AppState>,
    ApiPath(id): ApiPath<String>,
    ApiJson(body): ApiJson<UpdatePluginInstance>,
) -> Result<Json<PluginInstanceDto>, ApiError> {
    let input = InstanceInput {
        name: body.name,
        enabled: body.enabled,
        settings: body.settings,
        secrets: body.secrets,
    };
    let view = state.config()?.plugins.update(&id, input).await?;
    Ok(Json(view.into()))
}

/// Deletes an instance and its secrets.
pub async fn delete_instance(
    State(state): State<AppState>,
    ApiPath(id): ApiPath<String>,
) -> Result<StatusCode, ApiError> {
    state.config()?.plugins.delete(&id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Runs one health check of a stored instance now.
pub async fn test_instance(
    State(state): State<AppState>,
    ApiPath(id): ApiPath<String>,
) -> Result<Json<HealthCheckDto>, ApiError> {
    let status = state.config()?.plugins.test(&id).await?;
    Ok(Json(status.into()))
}

/// Checks settings that are not saved yet.
pub async fn test_unsaved(
    State(state): State<AppState>,
    ApiPath(plugin): ApiPath<String>,
    ApiJson(body): ApiJson<TestPluginSettings>,
) -> Result<Json<HealthCheckDto>, ApiError> {
    let status = state
        .config()?
        .plugins
        .test_unsaved(&plugin, body.settings, body.secrets)
        .await?;
    Ok(Json(status.into()))
}

/// Every instance with the result of its last scheduled or requested check.
pub async fn provider_statuses(
    State(state): State<AppState>,
) -> Result<Json<Vec<ProviderStatusDto>>, ApiError> {
    let statuses = state.config()?.plugins.statuses().await?;
    Ok(Json(
        statuses.into_iter().map(ProviderStatusDto::from).collect(),
    ))
}
