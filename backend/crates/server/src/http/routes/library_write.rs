//! Library write routes (M7-10, ADR 0013).
//!
//! Every route requires a session. Every destructive UI action is two-step:
//! the route accepts a delete flag, but the UI is the one that asks first.
//! The response tells the UI what happened so the UI can show the outcome
//! ("removed 8 episode files").
//!
//! The path splits series (Sonarr) and movies (Radarr) into explicit mounts
//! rather than a single `{kind}` parameter, so the router rejects a wrong
//! kind at match time instead of at runtime.

use std::{path::Path, sync::Arc};

use axum::{extract::State, Json};
use flasharr_core::{
    app::embedded_arr::{
        CatalogFile, CatalogHistoryEntry, EmbeddedCatalogStore, HistoryEventType,
    },
    domain::media::{ExternalIds, MediaRef},
    ports::{
        AddOptions, Clock, FileOps, ImportOptions, LibraryKind, LibraryManager, LibraryPatch,
        MonitorScope, RemoveOptions, RenameScope, SearchTarget,
    },
};
use flasharr_store::SqliteEmbeddedLibraryRepo;

use crate::bootstrap::system::SystemClock;
use crate::http::dto::library_write::{
    AddTitleRequest, BulkDeleteRequest, BulkEditRequest, BulkResultDto, CommandTicketDto,
    DeleteResultDto, DeleteTitleQuery, EditTitleRequest, ImportedFileDto, ManualImportRequest,
    MonitorRequest, SearchRequest,
};
use crate::http::{
    error::{ApiError, ErrorCode},
    extract::{ApiJson, ApiPath, ApiQuery},
    state::AppState,
};
use crate::infra::RealFileOps;

fn invalidate_library_cache(state: &AppState) {
    if let Some(lib) = &state.library {
        lib.invalidate();
    }
}

fn require_manager(
    state: &AppState,
    kind: LibraryKind,
) -> Result<Arc<dyn LibraryManager>, ApiError> {
    state.library_manager(kind).ok_or_else(|| {
        let name = match kind {
            LibraryKind::Sonarr => "Sonarr",
            LibraryKind::Radarr => "Radarr",
        };
        ApiError::new(
            ErrorCode::Unavailable,
            format!("{name} is not configured on this server."),
        )
    })
}

fn media_from_ids(
    kind: LibraryKind,
    tmdb_id: Option<u32>,
    tvdb_id: Option<u32>,
) -> Result<MediaRef, ApiError> {
    let (tmdb, tvdb) = match kind {
        LibraryKind::Sonarr => {
            let tvdb = tvdb_id.ok_or_else(|| {
                ApiError::bad_request("Sonarr requires a TVDB id to add a series.")
            })?;
            (None, Some(tvdb))
        }
        LibraryKind::Radarr => {
            let tmdb = tmdb_id.ok_or_else(|| {
                ApiError::bad_request("Radarr requires a TMDB id to add a movie.")
            })?;
            (Some(tmdb), None)
        }
    };
    Ok(MediaRef {
        kind: kind.media_kind(),
        ids: ExternalIds {
            tmdb,
            tvdb,
            imdb: None,
        },
        title: String::new(),
        year: None,
    })
}

// ---------------------------------------------------------------------------
// Add
// ---------------------------------------------------------------------------

async fn add_for(
    state: AppState,
    kind: LibraryKind,
    body: AddTitleRequest,
) -> Result<Json<CommandTicketDto>, ApiError> {
    let manager = require_manager(&state, kind)?;
    let media = media_from_ids(kind, body.tmdb_id, body.tvdb_id)?;
    let options = AddOptions {
        root_folder_id: body.root_folder_id,
        quality_profile_id: body.quality_profile_id,
        monitored: body.monitored,
        tags: body.tags,
        season_folder: body.season_folder,
        search_on_add: body.search_on_add,
    };
    let _guard = state.manual_grab_library_lock.lock().await;
    let item = manager.add(&media, &options).await?;
    invalidate_library_cache(&state);
    Ok(Json(CommandTicketDto {
        id: item.library_id.to_string(),
    }))
}

pub async fn add_series(
    State(state): State<AppState>,
    ApiJson(body): ApiJson<AddTitleRequest>,
) -> Result<Json<CommandTicketDto>, ApiError> {
    add_for(state, LibraryKind::Sonarr, body).await
}

pub async fn add_movies(
    State(state): State<AppState>,
    ApiJson(body): ApiJson<AddTitleRequest>,
) -> Result<Json<CommandTicketDto>, ApiError> {
    add_for(state, LibraryKind::Radarr, body).await
}

// ---------------------------------------------------------------------------
// Edit
// ---------------------------------------------------------------------------

async fn edit_for(
    state: AppState,
    kind: LibraryKind,
    id: i64,
    body: EditTitleRequest,
) -> Result<Json<CommandTicketDto>, ApiError> {
    let manager = require_manager(&state, kind)?;
    let patch = LibraryPatch {
        monitored: body.monitored,
        quality_profile_id: body.quality_profile_id,
        tags: body.tags,
        root_folder_id: body.root_folder_id,
        move_files: body.move_files,
        season_folder: body.season_folder,
        minimum_availability: body.minimum_availability,
    };
    let item = manager.update(id, &patch).await?;
    invalidate_library_cache(&state);
    Ok(Json(CommandTicketDto {
        id: item.library_id.to_string(),
    }))
}

pub async fn edit_series(
    State(state): State<AppState>,
    ApiPath(id): ApiPath<i64>,
    ApiJson(body): ApiJson<EditTitleRequest>,
) -> Result<Json<CommandTicketDto>, ApiError> {
    edit_for(state, LibraryKind::Sonarr, id, body).await
}

pub async fn edit_movies(
    State(state): State<AppState>,
    ApiPath(id): ApiPath<i64>,
    ApiJson(body): ApiJson<EditTitleRequest>,
) -> Result<Json<CommandTicketDto>, ApiError> {
    edit_for(state, LibraryKind::Radarr, id, body).await
}

// ---------------------------------------------------------------------------
// Delete
// ---------------------------------------------------------------------------

fn spawn_background_file_delete(
    state: AppState,
    repo: Arc<SqliteEmbeddedLibraryRepo>,
    kind: LibraryKind,
    jobs: Vec<(String, Vec<String>)>,
) {
    tokio::spawn(async move {
        let files = RealFileOps;
        let clock = SystemClock;
        for (title, paths) in jobs {
            let mut deleted = 0u32;
            let mut failed = 0u32;
            for raw_path in paths {
                if let Err(err) = files.remove_file(Path::new(&raw_path)).await {
                    failed = failed.saturating_add(1);
                    tracing::warn!(
                        kind = ?kind,
                        title = %title,
                        path = %raw_path,
                        error = %err,
                        "background library file delete failed"
                    );
                } else {
                    deleted = deleted.saturating_add(1);
                }
            }
            if deleted > 0 || failed > 0 {
                let now_ms = clock.now().millis();
                let message = if failed > 0 {
                    format!("Deleted {deleted} file(s) with title ({failed} failed).")
                } else {
                    format!("Deleted {deleted} file(s) with title.")
                };
                let entry = CatalogHistoryEntry {
                    id: 0,
                    kind,
                    movie_id: None,
                    series_id: None,
                    season_number: None,
                    episode_number: None,
                    event_type: HistoryEventType::Deleted,
                    release_title: title,
                    quality_name: None,
                    score: None,
                    source_id: None,
                    dedupe_key: None,
                    info_hash: None,
                    acquisition_id: None,
                    file_path: None,
                    message: Some(message),
                    created_at: now_ms,
                };
                if let Err(err) = repo.append_history(&entry, now_ms).await {
                    tracing::warn!(error = %err, "failed to record background delete history");
                }
            }
        }
        invalidate_library_cache(&state);
    });
}

async fn delete_catalog_entry(
    repo: &SqliteEmbeddedLibraryRepo,
    kind: LibraryKind,
    id: i64,
) -> Result<(String, Vec<CatalogFile>), ApiError> {
    let store: &dyn EmbeddedCatalogStore = repo;
    match kind {
        LibraryKind::Radarr => {
            let (movie, files) = store
                .delete_movie(id)
                .await?
                .ok_or_else(|| ApiError::new(ErrorCode::NotFound, format!("Movie {id} not found.")))?;
            Ok((movie.title, files))
        }
        LibraryKind::Sonarr => {
            let (series, files) = store
                .delete_series(id)
                .await?
                .ok_or_else(|| ApiError::new(ErrorCode::NotFound, format!("Series {id} not found.")))?;
            Ok((series.title, files))
        }
    }
}

async fn remove_for(
    state: AppState,
    kind: LibraryKind,
    id: i64,
    query: DeleteTitleQuery,
) -> Result<Json<DeleteResultDto>, ApiError> {
    if let Some(repo) = state.embedded_library.clone() {
        let (title, removed_files) = delete_catalog_entry(&repo, kind, id).await?;
        invalidate_library_cache(&state);
        let paths: Vec<String> = removed_files.into_iter().map(|f| f.absolute_path).collect();
        let queued = if query.delete_files {
            u32::try_from(paths.len()).unwrap_or(u32::MAX)
        } else {
            0
        };
        if query.delete_files && !paths.is_empty() {
            spawn_background_file_delete(state, repo, kind, vec![(title, paths)]);
        }
        return Ok(Json(DeleteResultDto {
            files_removed: queued,
        }));
    }
    let manager = require_manager(&state, kind)?;
    let options = RemoveOptions {
        delete_files: query.delete_files,
        add_import_list_exclusion: query.add_import_list_exclusion,
    };
    let outcome = manager.remove(id, &options).await?;
    invalidate_library_cache(&state);
    Ok(Json(DeleteResultDto {
        files_removed: outcome.files_removed,
    }))
}

pub async fn remove_series(
    State(state): State<AppState>,
    ApiPath(id): ApiPath<i64>,
    ApiQuery(query): ApiQuery<DeleteTitleQuery>,
) -> Result<Json<DeleteResultDto>, ApiError> {
    remove_for(state, LibraryKind::Sonarr, id, query).await
}

pub async fn remove_movies(
    State(state): State<AppState>,
    ApiPath(id): ApiPath<i64>,
    ApiQuery(query): ApiQuery<DeleteTitleQuery>,
) -> Result<Json<DeleteResultDto>, ApiError> {
    remove_for(state, LibraryKind::Radarr, id, query).await
}

// ---------------------------------------------------------------------------
// Bulk edit / delete
// ---------------------------------------------------------------------------

async fn bulk_edit_for(
    state: AppState,
    kind: LibraryKind,
    body: BulkEditRequest,
) -> Result<Json<BulkResultDto>, ApiError> {
    let manager = require_manager(&state, kind)?;
    let patch = LibraryPatch {
        monitored: body.patch.monitored,
        quality_profile_id: body.patch.quality_profile_id,
        tags: body.patch.tags,
        root_folder_id: body.patch.root_folder_id,
        move_files: body.patch.move_files,
        season_folder: body.patch.season_folder,
        minimum_availability: body.patch.minimum_availability,
    };
    let changed = manager.bulk_update(&body.ids, &patch).await?;
    invalidate_library_cache(&state);
    Ok(Json(BulkResultDto { changed }))
}

pub async fn bulk_edit_series(
    State(state): State<AppState>,
    ApiJson(body): ApiJson<BulkEditRequest>,
) -> Result<Json<BulkResultDto>, ApiError> {
    bulk_edit_for(state, LibraryKind::Sonarr, body).await
}

pub async fn bulk_edit_movies(
    State(state): State<AppState>,
    ApiJson(body): ApiJson<BulkEditRequest>,
) -> Result<Json<BulkResultDto>, ApiError> {
    bulk_edit_for(state, LibraryKind::Radarr, body).await
}

async fn bulk_delete_for(
    state: AppState,
    kind: LibraryKind,
    body: BulkDeleteRequest,
) -> Result<Json<DeleteResultDto>, ApiError> {
    if let Some(repo) = state.embedded_library.clone() {
        let mut jobs: Vec<(String, Vec<String>)> = Vec::new();
        let mut total_queued = 0u32;
        for id in body.ids {
            let (title, removed_files) = delete_catalog_entry(&repo, kind, id).await?;
            let paths: Vec<String> = removed_files.into_iter().map(|f| f.absolute_path).collect();
            if body.delete_files && !paths.is_empty() {
                total_queued =
                    total_queued.saturating_add(u32::try_from(paths.len()).unwrap_or(u32::MAX));
                jobs.push((title, paths));
            }
        }
        invalidate_library_cache(&state);
        if body.delete_files && !jobs.is_empty() {
            spawn_background_file_delete(state, repo, kind, jobs);
        }
        return Ok(Json(DeleteResultDto {
            files_removed: total_queued,
        }));
    }
    let manager = require_manager(&state, kind)?;
    let options = RemoveOptions {
        delete_files: body.delete_files,
        add_import_list_exclusion: body.add_import_list_exclusion,
    };
    let outcome = manager.bulk_remove(&body.ids, &options).await?;
    invalidate_library_cache(&state);
    Ok(Json(DeleteResultDto {
        files_removed: outcome.files_removed,
    }))
}

pub async fn bulk_delete_series(
    State(state): State<AppState>,
    ApiJson(body): ApiJson<BulkDeleteRequest>,
) -> Result<Json<DeleteResultDto>, ApiError> {
    bulk_delete_for(state, LibraryKind::Sonarr, body).await
}

pub async fn bulk_delete_movies(
    State(state): State<AppState>,
    ApiJson(body): ApiJson<BulkDeleteRequest>,
) -> Result<Json<DeleteResultDto>, ApiError> {
    bulk_delete_for(state, LibraryKind::Radarr, body).await
}

// ---------------------------------------------------------------------------
// Monitor (series only)
// ---------------------------------------------------------------------------

pub async fn monitor(
    State(state): State<AppState>,
    ApiPath(id): ApiPath<i64>,
    ApiJson(body): ApiJson<MonitorRequest>,
) -> Result<Json<BulkResultDto>, ApiError> {
    let manager = require_manager(&state, LibraryKind::Sonarr)?;
    let scope = match body.scope.as_str() {
        "series" => MonitorScope::Series {
            library_id: id,
            monitored: body.monitored,
        },
        "season" => MonitorScope::Season {
            library_id: id,
            season: body
                .season
                .ok_or_else(|| ApiError::bad_request("A season monitor request names a season."))?,
            monitored: body.monitored,
        },
        "episode" => MonitorScope::Episodes {
            library_id: id,
            episodes: vec![(
                body.season.ok_or_else(|| {
                    ApiError::bad_request("An episode monitor request names a season.")
                })?,
                body.episode.ok_or_else(|| {
                    ApiError::bad_request("An episode monitor request names an episode.")
                })?,
            )],
            monitored: body.monitored,
        },
        other => {
            return Err(ApiError::bad_request(format!(
                "Unknown monitor scope `{other}`. Expected series, season or episode."
            )))
        }
    };
    let changed = manager.set_monitored(&scope).await?;
    invalidate_library_cache(&state);
    Ok(Json(BulkResultDto { changed }))
}

// ---------------------------------------------------------------------------
// Search / refresh / rename
// ---------------------------------------------------------------------------

fn media_ref_for(kind: LibraryKind) -> MediaRef {
    MediaRef {
        kind: kind.media_kind(),
        ids: ExternalIds::default(),
        title: String::new(),
        year: None,
    }
}

async fn resolve_search_media(
    state: &AppState,
    kind: LibraryKind,
    id: i64,
) -> Result<MediaRef, ApiError> {
    let Some(raw_repo) = &state.embedded_library else {
        return Ok(media_ref_for(kind));
    };
    use flasharr_core::app::embedded_arr::EmbeddedCatalogStore;
    let repo: &dyn EmbeddedCatalogStore = raw_repo.as_ref();
    match kind {
        LibraryKind::Radarr => {
            let movie = repo
                .get_movie(id)
                .await?
                .ok_or_else(|| ApiError::not_found(format!("Movie {id} not found in library.")))?;
            Ok(MediaRef {
                kind: kind.media_kind(),
                ids: ExternalIds {
                    tmdb: (movie.tmdb_id > 0).then_some(movie.tmdb_id),
                    tvdb: None,
                    imdb: movie.imdb_id,
                },
                title: movie.title,
                year: movie.year,
            })
        }
        LibraryKind::Sonarr => {
            let series = repo
                .get_series(id)
                .await?
                .ok_or_else(|| ApiError::not_found(format!("Series {id} not found in library.")))?;
            Ok(MediaRef {
                kind: kind.media_kind(),
                ids: ExternalIds {
                    tmdb: series.tmdb_id.filter(|&n| n > 0),
                    tvdb: (series.tvdb_id > 0).then_some(series.tvdb_id),
                    imdb: series.imdb_id,
                },
                title: series.title,
                year: series.year,
            })
        }
    }
}

async fn search_for(
    state: AppState,
    kind: LibraryKind,
    id: i64,
    body: SearchRequest,
) -> Result<Json<CommandTicketDto>, ApiError> {
    let manager = require_manager(&state, kind)?;
    let target = match body.target.as_deref().unwrap_or("title") {
        "title" => match kind {
            LibraryKind::Sonarr => SearchTarget::Series,
            LibraryKind::Radarr => SearchTarget::Movie,
        },
        "season" => SearchTarget::Season {
            season: body
                .season
                .ok_or_else(|| ApiError::bad_request("A season search names a season."))?,
        },
        "episode" => SearchTarget::Episode {
            season: body
                .season
                .ok_or_else(|| ApiError::bad_request("An episode search names a season."))?,
            episode: body
                .episode
                .ok_or_else(|| ApiError::bad_request("An episode search names an episode."))?,
        },
        other => {
            return Err(ApiError::bad_request(format!(
                "Unknown search target `{other}`. Expected title, season or episode."
            )))
        }
    };
    let media = resolve_search_media(&state, kind, id).await?;
    let ticket = manager.search(&media, &target).await?;
    Ok(Json(CommandTicketDto { id: ticket.0 }))
}

pub async fn search_series(
    State(state): State<AppState>,
    ApiPath(id): ApiPath<i64>,
    ApiJson(body): ApiJson<SearchRequest>,
) -> Result<Json<CommandTicketDto>, ApiError> {
    search_for(state, LibraryKind::Sonarr, id, body).await
}

pub async fn search_movies(
    State(state): State<AppState>,
    ApiPath(id): ApiPath<i64>,
    ApiJson(body): ApiJson<SearchRequest>,
) -> Result<Json<CommandTicketDto>, ApiError> {
    search_for(state, LibraryKind::Radarr, id, body).await
}

async fn refresh_for(
    state: AppState,
    kind: LibraryKind,
    id: i64,
) -> Result<Json<CommandTicketDto>, ApiError> {
    let manager = require_manager(&state, kind)?;
    let ticket = manager.refresh(id).await?;
    invalidate_library_cache(&state);
    Ok(Json(CommandTicketDto { id: ticket.0 }))
}

pub async fn refresh_series(
    State(state): State<AppState>,
    ApiPath(id): ApiPath<i64>,
) -> Result<Json<CommandTicketDto>, ApiError> {
    refresh_for(state, LibraryKind::Sonarr, id).await
}

pub async fn refresh_movies(
    State(state): State<AppState>,
    ApiPath(id): ApiPath<i64>,
) -> Result<Json<CommandTicketDto>, ApiError> {
    refresh_for(state, LibraryKind::Radarr, id).await
}

async fn rename_for(
    state: AppState,
    kind: LibraryKind,
    id: i64,
) -> Result<Json<CommandTicketDto>, ApiError> {
    let manager = require_manager(&state, kind)?;
    let scope = match kind {
        LibraryKind::Sonarr => RenameScope::Series { library_id: id },
        LibraryKind::Radarr => RenameScope::Movie { library_id: id },
    };
    let ticket = manager.rename(&scope).await?;
    invalidate_library_cache(&state);
    Ok(Json(CommandTicketDto { id: ticket.0 }))
}

pub async fn rename_series(
    State(state): State<AppState>,
    ApiPath(id): ApiPath<i64>,
) -> Result<Json<CommandTicketDto>, ApiError> {
    rename_for(state, LibraryKind::Sonarr, id).await
}

pub async fn rename_movies(
    State(state): State<AppState>,
    ApiPath(id): ApiPath<i64>,
) -> Result<Json<CommandTicketDto>, ApiError> {
    rename_for(state, LibraryKind::Radarr, id).await
}

// ---------------------------------------------------------------------------
// Manual import / file delete
// ---------------------------------------------------------------------------

async fn import_for(
    state: AppState,
    kind: LibraryKind,
    body: ManualImportRequest,
) -> Result<Json<Vec<ImportedFileDto>>, ApiError> {
    let manager = require_manager(&state, kind)?;
    let options = ImportOptions {
        folder: body.folder,
        files: body.files,
        upgrade: body.upgrade,
    };
    let items = manager
        .import_files(body.library_id.unwrap_or(0), &options)
        .await?;
    invalidate_library_cache(&state);
    Ok(Json(
        items
            .into_iter()
            .map(|f| ImportedFileDto {
                path: f.path,
                quality: f.quality,
            })
            .collect(),
    ))
}

pub async fn import_series(
    State(state): State<AppState>,
    ApiJson(body): ApiJson<ManualImportRequest>,
) -> Result<Json<Vec<ImportedFileDto>>, ApiError> {
    import_for(state, LibraryKind::Sonarr, body).await
}

pub async fn import_movies(
    State(state): State<AppState>,
    ApiJson(body): ApiJson<ManualImportRequest>,
) -> Result<Json<Vec<ImportedFileDto>>, ApiError> {
    import_for(state, LibraryKind::Radarr, body).await
}

async fn remove_file_for(
    state: AppState,
    kind: LibraryKind,
    file_id: i64,
) -> Result<Json<DeleteResultDto>, ApiError> {
    let manager = require_manager(&state, kind)?;
    manager.remove_file(0, file_id).await?;
    invalidate_library_cache(&state);
    Ok(Json(DeleteResultDto { files_removed: 1 }))
}

pub async fn remove_file_series(
    State(state): State<AppState>,
    ApiPath(file_id): ApiPath<i64>,
) -> Result<Json<DeleteResultDto>, ApiError> {
    remove_file_for(state, LibraryKind::Sonarr, file_id).await
}

pub async fn remove_file_movies(
    State(state): State<AppState>,
    ApiPath(file_id): ApiPath<i64>,
) -> Result<Json<DeleteResultDto>, ApiError> {
    remove_file_for(state, LibraryKind::Radarr, file_id).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sonarr_requires_a_tvdb_id() {
        assert!(media_from_ids(LibraryKind::Sonarr, Some(1), None).is_err());
        assert!(media_from_ids(LibraryKind::Sonarr, None, Some(1)).is_ok());
    }

    #[test]
    fn radarr_requires_a_tmdb_id() {
        assert!(media_from_ids(LibraryKind::Radarr, None, Some(1)).is_err());
        assert!(media_from_ids(LibraryKind::Radarr, Some(1), None).is_ok());
    }
}
