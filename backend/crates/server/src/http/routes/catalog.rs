//! Catalog folder source management (`specs/fshare.md` rules 33–36).
//!
//! Routes (all require a session):
//! - `GET    /api/catalog/sources`          list all sources
//! - `POST   /api/catalog/sources`          add a source (Fshare folder or file URL)
//! - `POST   /api/catalog/sources/import`   bulk-import Fshare folder URLs or bundled list
//! - `DELETE /api/catalog/sources/:id`      remove a source and all its index items
//! - `GET    /api/catalog/sync-status`      current sync state
//! - `POST   /api/catalog/sync`             start an on-demand sync

use std::{
    collections::HashSet,
    path::Path,
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};

use async_trait::async_trait;
use axum::{extract::State, http::StatusCode, Json};
use flasharr_core::{
    domain::{ids::SourceId, CoreError},
    ports::CatalogIndex,
};
use flasharr_providers::fshare::{
    folders::{
        sync::{SourceRecord, SyncService},
        FolderSource,
    },
    links::{FshareLink, LinkKind},
};
use flasharr_store::{CatalogSource, SqliteCatalogIndex, SqliteCatalogSourceRepo};

use crate::http::{
    dto::catalog::{
        AddFolderSourceRequest, FolderSourceDto, FolderSourceListDto, ImportFolderSourcesRequest,
        ImportFolderSourcesResponse, SyncStatusDto,
    },
    error::{ApiError, ErrorCode},
    extract::{ApiJson, ApiPath},
    state::AppState,
};

/// Candidate filesystem locations for the bundled `fshare_folder_list.txt`.
const BUNDLED_FOLDER_LIST_PATHS: &[&str] = &[
    "fshare_folder_list.txt",
    "../fshare_folder_list.txt",
    "/app/fshare_folder_list.txt",
    "/appData/fshare_folder_list.txt",
    concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../fshare_folder_list.txt"
    ),
];

/// Callback invoked whenever a background or on-demand Fshare catalog sync completes.
#[async_trait]
pub trait CatalogSyncListener: Send + Sync {
    async fn on_catalog_synced(&self);
}

/// The shared catalog services attached to `AppState`. The sync service's own
/// run lock answers 409 when a sync is already in progress.
#[derive(Clone)]
pub struct CatalogServices {
    pub index: Arc<SqliteCatalogIndex>,
    pub source_repo: Arc<SqliteCatalogSourceRepo>,
    pub sync: Arc<SyncService<SqliteCatalogSourceRepo, SqliteCatalogIndex>>,
    pub on_synced: Option<Arc<dyn CatalogSyncListener>>,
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

async fn read_bundled_folder_list(candidates: &[&Path]) -> Result<String, ApiError> {
    for path in candidates {
        if let Ok(content) = tokio::fs::read_to_string(path).await {
            return Ok(content);
        }
    }
    Err(ApiError::not_found(
        "Bundled fshare_folder_list.txt is not available on this host.",
    ))
}

fn parse_imported_folder_source(token: &str, now: i64) -> Result<CatalogSource, CoreError> {
    let link = FshareLink::parse(token)?;
    if link.kind != LinkKind::Folder || link.des.is_some() {
        return Err(CoreError::invalid("Not an Fshare folder link."));
    }
    Ok(CatalogSource {
        source_id: link.code.clone(),
        url: token.trim().to_owned(),
        code: link.code.clone(),
        kind: "folder".to_owned(),
        label: link.code,
        token: link.token,
        created_at: now,
        updated_at: now,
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
    let trimmed_url = req.url.trim();
    let link = FshareLink::parse(trimmed_url)?;
    let now = now_millis();
    let label = req
        .label
        .filter(|l| !l.trim().is_empty())
        .map_or_else(|| link.code.clone(), |l| l.trim().to_owned());
    let kind = match link.kind {
        LinkKind::Folder => "folder",
        LinkKind::File => "file",
    };
    let source = CatalogSource {
        source_id: link.code.clone(),
        url: trimmed_url.to_owned(),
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

/// Bulk-imports newline/whitespace-separated Fshare folder URLs and/or the
/// bundled `fshare_folder_list.txt`, deduplicating against existing sources.
pub async fn import_sources(
    State(state): State<AppState>,
    ApiJson(req): ApiJson<ImportFolderSourcesRequest>,
) -> Result<Json<ImportFolderSourcesResponse>, ApiError> {
    let catalog = state.catalog.as_ref().ok_or_else(catalog_unavailable)?;
    let use_bundled = req.use_bundled_default.unwrap_or(false);
    if !use_bundled && req.content.is_none() {
        return Err(ApiError::from(CoreError::invalid(
            "Provide folder URLs in 'content' or set 'use_bundled_default' to true.",
        )));
    }

    let mut raw_blocks = Vec::new();
    if use_bundled {
        let paths: Vec<&Path> = BUNDLED_FOLDER_LIST_PATHS.iter().map(Path::new).collect();
        raw_blocks.push(read_bundled_folder_list(&paths).await?);
    }
    if let Some(content) = req.content {
        raw_blocks.push(content);
    }

    let existing = catalog.source_repo.list().await?;
    let mut seen_codes: HashSet<String> = existing.into_iter().map(|s| s.code).collect();

    let now = now_millis();
    let mut added: usize = 0;
    let mut skipped: usize = 0;
    let mut invalid: usize = 0;
    let mut to_insert = Vec::new();

    for block in &raw_blocks {
        for line in block.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            for token in trimmed.split_whitespace() {
                if token.starts_with('#') {
                    break;
                }
                if let Ok(source) = parse_imported_folder_source(token, now) {
                    if seen_codes.insert(source.code.clone()) {
                        to_insert.push(source);
                        added += 1;
                    } else {
                        skipped += 1;
                    }
                } else {
                    invalid += 1;
                }
            }
        }
    }

    catalog.source_repo.upsert_batch(to_insert).await?;

    Ok(Json(ImportFolderSourcesResponse {
        added,
        skipped,
        invalid,
        total: seen_codes.len(),
    }))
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
    let listener = catalog.on_synced.clone();
    match sync.try_start_and_then(records, move |_| async move {
        if let Some(hook) = listener {
            hook.on_catalog_synced().await;
        }
    }) {
        Ok(()) => Ok(StatusCode::ACCEPTED),
        Err(error) if error.message().contains("already running") => {
            Err(ApiError::new(ErrorCode::Conflict, error.message()))
        }
        Err(error) => Err(ApiError::from(error)),
    }
}

#[cfg(test)]
mod tests {
    use std::{path::Path, sync::Arc};

    use async_trait::async_trait;
    use axum::{
        body::{to_bytes, Body},
        http::{header, Method, Request, StatusCode},
        Router,
    };
    use flasharr_store::Store;
    use serde_json::{json, Value};
    use tempfile::TempDir;
    use tower::ServiceExt;

    use super::*;
    use crate::http::{
        api_router,
        auth_layer::{SessionUser, SessionValidator, SESSION_COOKIE},
        routes::testing::call,
    };

    const TEST_TOKEN: &str = "valid-session-token";

    struct AcceptTestSession;

    #[async_trait]
    impl SessionValidator for AcceptTestSession {
        async fn validate(&self, token: &str) -> Option<SessionUser> {
            (token == TEST_TOKEN).then_some(SessionUser {
                user_id: 1,
                role: flasharr_core::ports::UserRole::Admin,
            })
        }
    }

    async fn authed_router() -> (TempDir, Router, Arc<CatalogServices>) {
        let dir = TempDir::new().unwrap();
        let store = Store::open(dir.path()).await.unwrap();
        let index = Arc::new(SqliteCatalogIndex::new(store.clone()));
        let source_repo = Arc::new(SqliteCatalogSourceRepo::new(store));
        let sync =
            Arc::new(SyncService::new(Arc::clone(&source_repo), Arc::clone(&index)).unwrap());
        let services = Arc::new(CatalogServices {
            index,
            source_repo,
            sync,
            on_synced: None,
        });
        let state = AppState::new(Arc::new(AcceptTestSession), vec!["catalog".to_owned()])
            .with_catalog(Arc::clone(&services));
        (dir, api_router(state), services)
    }

    async fn send(
        router: &Router,
        method: Method,
        path: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let raw_body = body.map_or_else(Body::empty, |b| Body::from(b.to_string()));
        let req = Request::builder()
            .method(method)
            .uri(path)
            .header(header::COOKIE, format!("{SESSION_COOKIE}={TEST_TOKEN}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(raw_body)
            .unwrap();
        let res = router.clone().oneshot(req).await.unwrap();
        let status = res.status();
        let bytes = to_bytes(res.into_body(), 4 * 1024 * 1024).await.unwrap();
        let json = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        (status, json)
    }

    #[tokio::test]
    async fn list_sources_requires_session() {
        let (status, body) = call(Method::GET, "/api/catalog/sources").await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert_eq!(body["error"]["code"], "session_required");
    }

    #[tokio::test]
    async fn import_sources_requires_session() {
        let (status, body) = call(Method::POST, "/api/catalog/sources/import").await;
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

    #[tokio::test]
    async fn add_list_and_remove_single_source() {
        let (_dir, router, _services) = authed_router().await;

        let (status, added) = send(
            &router,
            Method::POST,
            "/api/catalog/sources",
            Some(json!({
                "url": "https://www.fshare.vn/folder/ABC123XYZ?token=1700000001",
                "label": "Movies 4K"
            })),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED);
        assert_eq!(added["source_id"], "ABC123XYZ");
        assert_eq!(added["code"], "ABC123XYZ");
        assert_eq!(added["kind"], "folder");
        assert_eq!(added["label"], "Movies 4K");

        let (status, listed) = send(&router, Method::GET, "/api/catalog/sources", None).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(listed["sources"].as_array().unwrap().len(), 1);
        assert_eq!(listed["sources"][0]["label"], "Movies 4K");

        let (status, _) = send(
            &router,
            Method::DELETE,
            "/api/catalog/sources/ABC123XYZ",
            None,
        )
        .await;
        assert_eq!(status, StatusCode::NO_CONTENT);

        let (status, after) = send(&router, Method::GET, "/api/catalog/sources", None).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(after["sources"].as_array().unwrap().len(), 0);
    }

    #[tokio::test]
    async fn import_parses_comments_whitespace_deduplicates_and_counts_invalid() {
        let (_dir, router, _services) = authed_router().await;

        // Seed one existing source first.
        let (status, _) = send(
            &router,
            Method::POST,
            "/api/catalog/sources",
            Some(json!({ "url": "https://www.fshare.vn/folder/EXISTING1" })),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED);

        let content = "\
            # Header comment\n\
            \n\
            https://www.fshare.vn/folder/EXISTING1\n\
            https://www.fshare.vn/folder/NEWONE111 https://fshare.vn/folder/NEWTWO222?token=999\n\
            https://www.fshare.vn/folder/NEWONE111 # duplicate in same payload\n\
            not-a-url\n\
            https://evil.example/folder/BADHOST\n\
            https://www.fshare.vn/file/NOTAFOLDER\n\
        ";
        let (status, res) = send(
            &router,
            Method::POST,
            "/api/catalog/sources/import",
            Some(json!({ "content": content })),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(res["added"], 2);
        assert_eq!(res["skipped"], 2);
        assert_eq!(res["invalid"], 3);
        assert_eq!(res["total"], 3);

        let (_, listed) = send(&router, Method::GET, "/api/catalog/sources", None).await;
        assert_eq!(listed["sources"].as_array().unwrap().len(), 3);
    }

    #[tokio::test]
    async fn import_rejects_empty_request_without_content_or_bundled_flag() {
        let (_dir, router, _services) = authed_router().await;
        let (status, body) = send(
            &router,
            Method::POST,
            "/api/catalog/sources/import",
            Some(json!({})),
        )
        .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(body["error"]["code"], "invalid");
    }

    #[tokio::test]
    async fn read_bundled_list_returns_not_found_when_missing() {
        let missing = [Path::new("/nonexistent/flasharr/fshare_folder_list.txt")];
        let err = read_bundled_folder_list(&missing).await.unwrap_err();
        assert_eq!(err.status(), StatusCode::NOT_FOUND);
        assert_eq!(err.code(), ErrorCode::NotFound);
    }

    #[tokio::test]
    async fn import_bundled_default_loads_full_production_list_and_deduplicates() {
        let (_dir, router, _services) = authed_router().await;

        let (status, first) = send(
            &router,
            Method::POST,
            "/api/catalog/sources/import",
            Some(json!({ "use_bundled_default": true })),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(first["added"], 6178);
        assert_eq!(first["invalid"], 0);
        assert_eq!(first["total"], 6178);

        // Second import skips every entry without adding duplicates.
        let (status, second) = send(
            &router,
            Method::POST,
            "/api/catalog/sources/import",
            Some(json!({ "use_bundled_default": true })),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(second["added"], 0);
        assert!(second["skipped"].as_u64().unwrap() >= 6178);
        assert_eq!(second["invalid"], 0);
        assert_eq!(second["total"], 6178);
    }

    #[tokio::test]
    async fn sync_now_and_sync_status_work_cleanly() {
        let (_dir, router, _services) = authed_router().await;

        let (status, initial) = send(&router, Method::GET, "/api/catalog/sync-status", None).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(initial["status"], "idle");
        assert_eq!(initial["total_items"], 0);

        // With zero sources configured, sync_now accepts (202) and finishes cleanly with 0 network calls.
        let (status, _) = send(&router, Method::POST, "/api/catalog/sync", None).await;
        assert_eq!(status, StatusCode::ACCEPTED);
    }
}
