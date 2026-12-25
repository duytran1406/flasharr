//! 1-Click external Sonarr/Radarr v3+ migration endpoints and existing-disk
//! library folder scan & adoption endpoint (KR4.2 & KR4.3).
//!
//! - `POST /api/library/migrate/arr/preview`
//! - `POST /api/library/migrate/arr`
//! - `POST /api/library/scan`

mod arr_import;
mod disk_scan;
mod helpers;

#[cfg(test)]
mod tests;

use std::sync::Arc;

use axum::{extract::State, Json};
use flasharr_providers::arr_migrate::ArrSourceKind;

use crate::http::{
    dto::library_migrate::{
        ArrMigrateExecuteRequest, ArrMigrateExecuteResponse, ArrMigratePreviewRequest,
        ArrMigratePreviewResponse, LibraryDiskScanRequest, LibraryDiskScanResponse,
    },
    error::ApiError,
    extract::ApiJson,
    state::AppState,
};

use self::{
    arr_import::{build_migration_client, import_arr_snapshot},
    disk_scan::{build_disk_scanner, collect_scan_targets, run_disk_scan_adoption, ScanScope},
};

/// `POST /api/library/migrate/arr/preview`
pub async fn preview_arr(
    State(_state): State<AppState>,
    ApiJson(req): ApiJson<ArrMigratePreviewRequest>,
) -> Result<Json<ArrMigratePreviewResponse>, ApiError> {
    let client = build_migration_client(req.kind, &req.url, &req.api_key)?;
    let preview = client.preview().await?;
    let titles_count = match preview.source_kind {
        ArrSourceKind::Radarr => preview.movie_count,
        ArrSourceKind::Sonarr => preview.series_count,
    };
    let app_name = preview
        .system
        .app_name
        .unwrap_or_else(|| preview.source_kind.display_name().to_owned());
    Ok(Json(ArrMigratePreviewResponse {
        app_name,
        version: preview.system.version,
        root_folders: preview.root_folders,
        quality_profiles: preview.quality_profile_count,
        tags: preview.tag_count,
        titles_count,
        monitored_count: preview.monitored_count,
        episodes_count: preview.episode_count,
        files_count: preview.existing_file_count,
    }))
}

/// `POST /api/library/migrate/arr`
pub async fn execute_arr(
    State(state): State<AppState>,
    ApiJson(req): ApiJson<ArrMigrateExecuteRequest>,
) -> Result<Json<ArrMigrateExecuteResponse>, ApiError> {
    let repo = Arc::clone(state.embedded_library()?);
    let client = build_migration_client(req.kind, &req.url, &req.api_key)?;
    let mappings: Vec<(String, String)> = req
        .path_mappings
        .iter()
        .map(|m| (m.from.clone(), m.to.clone()))
        .collect();
    let snapshot = client.export_snapshot(&mappings).await?;
    let monitored_only = req.monitored_only.unwrap_or(false);
    let resp = import_arr_snapshot(&repo, &snapshot, monitored_only).await?;
    reconcile_imported_collections(&state, &repo).await?;
    Ok(Json(resp))
}

/// `POST /api/library/scan`
pub async fn scan_disk(
    State(state): State<AppState>,
    ApiJson(req): ApiJson<LibraryDiskScanRequest>,
) -> Result<Json<LibraryDiskScanResponse>, ApiError> {
    let repo = Arc::clone(state.embedded_library()?);
    let scope = ScanScope::parse(req.kind.as_deref())?;
    let targets = collect_scan_targets(&state, &repo, scope, req.path.as_deref()).await?;
    let scanner = build_disk_scanner(&state);
    let resp = run_disk_scan_adoption(&repo, &scanner, &targets).await?;
    reconcile_imported_collections(&state, &repo).await?;
    Ok(Json(resp))
}

/// Refresh membership only; unavailable metadata must not block offline imports.
async fn reconcile_imported_collections(
    state: &AppState,
    repo: &flasharr_store::SqliteEmbeddedLibraryRepo,
) -> Result<(), ApiError> {
    let providers = state
        .config
        .as_ref()
        .map(|cfg| cfg.registry.metadata_providers())
        .unwrap_or_default();
    for collection in repo.list_collections().await? {
        flasharr_core::app::embedded_arr::collections::attach_discovered_members(
            repo,
            &providers,
            collection.id,
            collection.tmdb_id,
            helpers::now_epoch_ms(),
        )
        .await?;
    }
    state.events.publish(
        flasharr_core::domain::event::Topic::Acquisition,
        flasharr_core::domain::event::DomainEvent::SettingsChanged {
            section: "library_collections".into(),
        },
    );
    Ok(())
}
