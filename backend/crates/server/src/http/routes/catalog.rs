//! Catalog folder source management (`specs/fshare.md` rules 33–36).
//!
//! Routes (all require a session):
//! - `GET    /api/catalog/sources`       list all sources
//! - `POST   /api/catalog/sources`       add a source (Fshare folder or file URL)
//! - `DELETE /api/catalog/sources/:id`   remove a source and all its index items
//! - `GET    /api/catalog/sync-status`   current sync state
//! - `POST   /api/catalog/sync`          start an on-demand sync

use std::{
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};

use axum::{extract::State, http::StatusCode, Json};
use flasharr_core::{
    domain::{ids::SourceId, CoreError},
    ports::CatalogIndex,
};
use flasharr_providers::fshare::folders::{
    sync::{SourceRecord, SyncService},
    FolderSource,
};
use flasharr_store::{CatalogSource, SqliteCatalogIndex, SqliteCatalogSourceRepo};

use crate::http::{
    dto::catalog::{AddFolderSourceRequest, FolderSourceDto, FolderSourceListDto, SyncStatusDto},
    error::{ApiError, ErrorCode},
    extract::{ApiJson, ApiPath},
    state::AppState,
};

/// The shared catalog services attached to `AppState`. The sync service's own
/// run lock answers 409 when a sync is already in progress.
#[derive(Clone)]
pub struct CatalogServices {
    pub index: Arc<SqliteCatalogIndex>,
    pub source_repo: Arc<SqliteCatalogSourceRepo>,
    pub sync: Arc<SyncService<SqliteCatalogSourceRepo, SqliteCatalogIndex>>,
}

/// Builds the one `FolderSource` of a stored source row.
pub fn folder_source_of(source: &CatalogSource) -> Result<FolderSource, CoreError> {
    Ok(FolderSource {
        code: source.code.clone(),
        is_folder: source.kind == "folder",
        label: source.label.clone(),
        token: source.token.clone(),
        url: source.url.clone(),
    })
}

/// The records one sync runs over, from the store's source rows.
pub async fn source_records(
    repo: &SqliteCatalogSourceRepo,
) -> Result<Vec<SourceRecord>, CoreError> {
    let rows = repo.list().await?;
    rows.iter()
        .map(|row| {
            Ok(SourceRecord {
                source_id: SourceId::new(&row.source_id)?,
                source: folder_source_of(row)?,
                incremental: true,
            })
        })
        .collect()
}

fn catalog_unavailable() -> ApiError {
    ApiError::new(
        ErrorCode::Unavailable,
        "Catalog is not available in this build.",
    )
}

/// Unix epoch milliseconds, for `created_at` / `updated_at`.
fn now_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| {
            i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX)
        })
}

/// Lists all configured folder sources.
pub async fn list_sources(
    State(state): State<AppState>,
) -> Result<Json<FolderSourceListDto>, ApiError> {
    let catalog = state.catalog.as_ref().ok_or_else(catalog_unavailable)?;
    let sources = catalog.source_repo.list().await?;
    let dtos = sources.into_iter().map(FolderSourceDto::from).collect();
    Ok(Json(FolderSourceListDto { sources: dtos }))
}

/// Adds a new folder source (validates the URL and stores it).
pub async fn add_source(
    State(state): State<AppState>,
    ApiJson(req): ApiJson<AddFolderSourceRequest>,
) -> Result<(StatusCode, Json<FolderSourceDto>), ApiError> {
    let catalog = state.catalog.as_ref().ok_or_else(catalog_unavailable)?;
    let link = flasharr_providers::fshare::links::FshareLink::parse(&req.url)?;
    let now = now_millis();
    let label = req
        .label
        .filter(|l| !l.trim().is_empty())
        .unwrap_or_else(|| link.code.clone());
    let kind = match link.kind {
        flasharr_providers::fshare::links::LinkKind::Folder => "folder",
        flasharr_providers::fshare::links::LinkKind::File => "file",
    };
    let source = CatalogSource {
        source_id: link.code.clone(),
        url: req.url.clone(),
        code: link.code.clone(),
        kind: kind.to_owned(),
        label,
        token: link.token.clone(),
        created_at: now,
        updated_at: now,
    };
    catalog.source_repo.upsert(source.clone()).await?;
    Ok((StatusCode::CREATED, Json(FolderSourceDto::from(source))))
}

/// Removes a source and all its catalog items.
pub async fn remove_source(
    State(state): State<AppState>,
    ApiPath(id): ApiPath<String>,
) -> Result<StatusCode, ApiError> {
    let catalog = state.catalog.as_ref().ok_or_else(catalog_unavailable)?;
    let source_id = SourceId::new(&id)?;
    catalog.source_repo.delete(&id).await?;
    catalog.index.remove_source(&source_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Returns the current sync status (item count and last-sync timestamp).
pub async fn sync_status(State(state): State<AppState>) -> Result<Json<SyncStatusDto>, ApiError> {
    let catalog = state.catalog.as_ref().ok_or_else(catalog_unavailable)?;
    let status = catalog
        .source_repo
        .get_meta("sync_status")
        .await?
        .unwrap_or_else(|| "idle".to_owned());
    let total_items = catalog
        .source_repo
        .get_meta("total_items")
        .await?
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let last_sync = catalog
        .source_repo
        .get_meta("last_sync")
        .await?
        .and_then(|s| s.parse().ok());
    let last_error = catalog
        .source_repo
        .get_meta("last_error")
        .await?
        .filter(|s| !s.is_empty());
    Ok(Json(SyncStatusDto {
        status,
        total_items,
        last_sync,
        last_error,
    }))
}

/// Starts an on-demand sync. The sync runs in the background so the request
/// answers immediately; the status endpoint reports the progress.
pub async fn sync_now(State(state): State<AppState>) -> Result<StatusCode, ApiError> {
    let catalog = state.catalog.as_ref().ok_or_else(catalog_unavailable)?;
    let records = source_records(&catalog.source_repo).await?;
    let sync = Arc::clone(&catalog.sync);
    match sync.try_start(records) {
        Ok(()) => Ok(StatusCode::ACCEPTED),
        Err(error) => Err(ApiError::from(error)),
    }
}

#[cfg(test)]
mod tests {
    use axum::http::{Method, StatusCode};

    use crate::http::routes::testing::call;

    #[tokio::test]
    async fn list_sources_requires_session() {
        let (status, body) = call(Method::GET, "/api/catalog/sources").await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert_eq!(body["error"]["code"], "session_required");
    }

    #[tokio::test]
    async fn sync_status_requires_session() {
        let (status, _) = call(Method::GET, "/api/catalog/sync-status").await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn sync_now_requires_session() {
        let (status, _) = call(Method::POST, "/api/catalog/sync").await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }
}
