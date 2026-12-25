//! Library admin routes (M7-11, ADR 0013).
//!
//! Instance-level operations on Sonarr/Radarr: queue, history, blocklist,
//! wanted, disk space, health, status, scheduled tasks, and library sync.
//! All routes require a session and fan out to every configured instance.

use std::sync::Arc;

use axum::{extract::State, Json};
use flasharr_core::{
    app::library::ListKind,
    ports::{
        BlocklistItem, DiskSpace, HistoryItem, InstanceHealth, InstanceStatus, LibraryAdmin,
        LibraryKind, QueueItem, ScheduledTask, WantedItem,
    },
};

use crate::http::{
    dto::library_admin::{
        AdminCommandDto, BlocklistDto, BlocklistItemDto, DiskSpaceDto, DiskSpaceListDto,
        HealthItemDto, HealthListDto, HistoryItemDto, HistoryListDto, InstanceActionResultDto,
        InstanceStatusDto, InstanceStatusListDto, LibraryInstanceQuery, QueueItemDto, QueueListDto,
        RunTaskRequest, ScheduledTaskDto, SweepResultDto, SyncResultDto, TaskListDto,
        WantedItemDto, WantedListDto, WantedSearchRequest,
    },
    error::{ApiError, ErrorCode},
    extract::{ApiJson, ApiPath, ApiQuery},
    state::AppState,
};

fn kind_name(kind: LibraryKind) -> &'static str {
    match kind {
        LibraryKind::Sonarr => "sonarr",
        LibraryKind::Radarr => "radarr",
    }
}

fn all_admins(state: &AppState) -> Result<Vec<Arc<dyn LibraryAdmin>>, ApiError> {
    let admins = state.all_library_admins();
    if admins.is_empty() {
        return Err(ApiError::new(
            ErrorCode::Unavailable,
            "No Sonarr or Radarr instance is configured.",
        ));
    }
    Ok(admins)
}

/// The instances an id-targeted action may act on.
///
/// Sonarr and Radarr number their queue, history and blocklist rows
/// independently, so a bare id is ambiguous when both apps are configured:
/// without a `library` filter, id 3 exists in both apps. The filter names the
/// instance; an unknown name is a 400, and a name no instance has is a 503.
fn target_admins(
    state: &AppState,
    library: Option<&str>,
) -> Result<Vec<Arc<dyn LibraryAdmin>>, ApiError> {
    let admins = all_admins(state)?;
    let Some(name) = library else {
        return Ok(admins);
    };
    let kind = match name.to_ascii_lowercase().as_str() {
        "sonarr" => LibraryKind::Sonarr,
        "radarr" => LibraryKind::Radarr,
        other => {
            return Err(ApiError::bad_request(format!(
                "Unknown library `{other}`. Expected sonarr or radarr."
            )))
        }
    };
    let kept: Vec<Arc<dyn LibraryAdmin>> = admins
        .into_iter()
        .filter(|admin| admin.kind() == kind)
        .collect();
    if kept.is_empty() {
        let app = match kind {
            LibraryKind::Sonarr => "Sonarr",
            LibraryKind::Radarr => "Radarr",
        };
        return Err(ApiError::new(
            ErrorCode::Unavailable,
            format!("{app} is not configured on this server."),
        ));
    }
    Ok(kept)
}

fn acted_on(admin: &Arc<dyn LibraryAdmin>) -> InstanceActionResultDto {
    InstanceActionResultDto {
        library: kind_name(admin.kind()).to_owned(),
    }
}

/// `GET /api/arr/queue`
pub async fn queue(State(state): State<AppState>) -> Result<Json<QueueListDto>, ApiError> {
    let admins = all_admins(&state)?;
    let mut items = Vec::new();
    for admin in &admins {
        for q in admin.queue().await? {
            items.push(queue_item_dto(q));
        }
    }
    Ok(Json(QueueListDto { items }))
}

fn queue_item_dto(q: QueueItem) -> QueueItemDto {
    QueueItemDto {
        id: q.id,
        title: q.title,
        status: q.status,
        progress: q.progress,
        size: q.size,
        size_left: q.size_left,
        eta: q.eta,
        library: kind_name(q.kind).to_owned(),
    }
}

/// `DELETE /api/arr/queue/:id`
pub async fn remove_queue_item(
    State(state): State<AppState>,
    ApiPath(id): ApiPath<i64>,
    ApiQuery(query): ApiQuery<LibraryInstanceQuery>,
) -> Result<Json<InstanceActionResultDto>, ApiError> {
    let admins = target_admins(&state, query.library.as_deref())?;
    for admin in &admins {
        if admin.remove_from_queue(id).await.is_ok() {
            return Ok(Json(acted_on(admin)));
        }
    }
    Err(ApiError::not_found("No queue item with that id was found."))
}

/// `POST /api/arr/queue/grab/:id`
pub async fn grab_queue_item(
    State(state): State<AppState>,
    ApiPath(id): ApiPath<i64>,
    ApiQuery(query): ApiQuery<LibraryInstanceQuery>,
) -> Result<Json<InstanceActionResultDto>, ApiError> {
    let admins = target_admins(&state, query.library.as_deref())?;
    for admin in &admins {
        if admin.grab(id).await.is_ok() {
            return Ok(Json(acted_on(admin)));
        }
    }
    Err(ApiError::not_found("No queue item with that id was found."))
}

/// `POST /api/arr/queue/sweep` — clears the blocklist in bulk on every instance.
pub async fn queue_sweep(State(state): State<AppState>) -> Result<Json<SweepResultDto>, ApiError> {
    let admins = all_admins(&state)?;
    let mut removed = 0usize;
    for admin in &admins {
        removed += admin.clear_blocklist().await.unwrap_or(0);
    }
    Ok(Json(SweepResultDto { removed }))
}

/// `GET /api/arr/history`
pub async fn history(State(state): State<AppState>) -> Result<Json<HistoryListDto>, ApiError> {
    let admins = all_admins(&state)?;
    let mut items = Vec::new();
    for admin in &admins {
        for h in admin.history().await? {
            items.push(history_item_dto(h));
        }
    }
    Ok(Json(HistoryListDto { items }))
}

fn history_item_dto(h: HistoryItem) -> HistoryItemDto {
    HistoryItemDto {
        id: h.id,
        title: h.title,
        event_type: h.event_type,
        quality: h.quality,
        downloaded: h.downloaded,
        library: kind_name(h.kind).to_owned(),
        failed: h.failed,
    }
}

/// `POST /api/arr/history/:id/failed`
pub async fn mark_history_failed(
    State(state): State<AppState>,
    ApiPath(id): ApiPath<i64>,
    ApiQuery(query): ApiQuery<LibraryInstanceQuery>,
) -> Result<Json<InstanceActionResultDto>, ApiError> {
    let admins = target_admins(&state, query.library.as_deref())?;
    for admin in &admins {
        if admin.resolve_failed_import(id).await.is_ok() {
            return Ok(Json(acted_on(admin)));
        }
    }
    Err(ApiError::not_found(
        "No history item with that id was found.",
    ))
}

/// `GET /api/arr/blocklist`
pub async fn blocklist(State(state): State<AppState>) -> Result<Json<BlocklistDto>, ApiError> {
    let admins = all_admins(&state)?;
    let mut items = Vec::new();
    for admin in &admins {
        for b in admin.blocklist().await? {
            items.push(blocklist_item_dto(b));
        }
    }
    Ok(Json(BlocklistDto { items }))
}

fn blocklist_item_dto(b: BlocklistItem) -> BlocklistItemDto {
    BlocklistItemDto {
        id: b.id,
        title: b.title,
        quality: b.quality,
        library: kind_name(b.kind).to_owned(),
    }
}

/// `DELETE /api/arr/blocklist/:id`
pub async fn remove_blocklist_item(
    State(state): State<AppState>,
    ApiPath(id): ApiPath<i64>,
    ApiQuery(query): ApiQuery<LibraryInstanceQuery>,
) -> Result<Json<InstanceActionResultDto>, ApiError> {
    let admins = target_admins(&state, query.library.as_deref())?;
    for admin in &admins {
        if admin.remove_blocklist(id).await.is_ok() {
            return Ok(Json(acted_on(admin)));
        }
    }
    Err(ApiError::not_found(
        "No blocklist item with that id was found.",
    ))
}

/// `DELETE /api/arr/blocklist` — clear all.
pub async fn clear_blocklist(
    State(state): State<AppState>,
) -> Result<Json<SweepResultDto>, ApiError> {
    let admins = all_admins(&state)?;
    let mut removed = 0usize;
    for admin in &admins {
        removed += admin.clear_blocklist().await.unwrap_or(0);
    }
    Ok(Json(SweepResultDto { removed }))
}

/// `GET /api/arr/wanted/missing`
pub async fn wanted_missing(
    State(state): State<AppState>,
) -> Result<Json<WantedListDto>, ApiError> {
    let admins = all_admins(&state)?;
    let mut items = Vec::new();
    for admin in &admins {
        for w in admin.missing().await? {
            items.push(wanted_item_dto(w));
        }
    }
    Ok(Json(WantedListDto { items }))
}

/// `GET /api/arr/wanted/cutoff`
pub async fn wanted_cutoff(State(state): State<AppState>) -> Result<Json<WantedListDto>, ApiError> {
    let admins = all_admins(&state)?;
    let mut items = Vec::new();
    for admin in &admins {
        for w in admin.cutoff().await? {
            items.push(wanted_item_dto(w));
        }
    }
    Ok(Json(WantedListDto { items }))
}

fn wanted_item_dto(w: WantedItem) -> WantedItemDto {
    WantedItemDto {
        id: w.id,
        title: w.title,
        year: w.year,
        library: kind_name(w.kind).to_owned(),
        monitored: w.monitored,
        has_file: w.has_file,
    }
}

/// `POST /api/arr/wanted/search`
pub async fn wanted_search(
    State(state): State<AppState>,
    ApiJson(body): ApiJson<WantedSearchRequest>,
) -> Result<Json<AdminCommandDto>, ApiError> {
    let admins = all_admins(&state)?;
    let mut ids = Vec::new();
    for admin in &admins {
        let ticket = admin.search_missing(body.cutoff).await?;
        ids.push(ticket.0);
    }
    Ok(Json(AdminCommandDto { id: ids.join(",") }))
}

/// `GET /api/arr/disk-space`
pub async fn disk_space(State(state): State<AppState>) -> Result<Json<DiskSpaceListDto>, ApiError> {
    let admins = all_admins(&state)?;
    let mut items = Vec::new();
    for admin in &admins {
        for d in admin.disk_space().await? {
            items.push(disk_space_dto(d));
        }
    }
    let (unique_total, unique_free) = deduplicate_disk_space(&items);
    Ok(Json(DiskSpaceListDto {
        items,
        unique_total_space: Some(unique_total),
        unique_free_space: Some(unique_free),
    }))
}

fn disk_space_dto(d: DiskSpace) -> DiskSpaceDto {
    let volume_id = resolve_volume_id(&d.path);
    DiskSpaceDto {
        path: d.path,
        free_space: d.free_space,
        total_space: d.total_space,
        volume_id,
    }
}

fn resolve_volume_id(raw_path: &str) -> Option<String> {
    let trimmed = raw_path.trim();
    if trimmed.is_empty() {
        return None;
    }
    let mut cursor = Some(std::path::Path::new(trimmed));
    while let Some(candidate) = cursor {
        if let Ok(meta) = std::fs::metadata(candidate) {
            #[cfg(unix)]
            {
                use std::os::unix::fs::MetadataExt;
                return Some(format!("dev:{}", meta.dev()));
            }
            #[cfg(not(unix))]
            {
                let _ = meta;
                return None;
            }
        }
        cursor = candidate.parent().filter(|p| !p.as_os_str().is_empty());
    }
    None
}

fn deduplicate_disk_space(items: &[DiskSpaceDto]) -> (i64, i64) {
    let mut seen_volumes = std::collections::HashSet::<String>::new();
    let mut seen_paths = std::collections::HashSet::<String>::new();
    let mut seen_stats = Vec::<(i64, i64)>::new();
    let mut total = 0i64;
    let mut free = 0i64;

    for item in items {
        let item_total = item.total_space.max(0);
        let item_free = item.free_space.max(0);
        let normalized_path = item.path.trim_end_matches('/');
        let path_key = if normalized_path.is_empty() {
            "/"
        } else {
            normalized_path
        };

        let is_duplicate = if let Some(ref vol) = item.volume_id {
            !seen_volumes.insert(vol.clone())
        } else if !seen_paths.insert(path_key.to_owned()) {
            true
        } else {
            item_total > 0 && seen_stats.contains(&(item_total, item_free))
        };

        if !is_duplicate {
            if item.volume_id.is_none() && item_total > 0 {
                seen_stats.push((item_total, item_free));
            }
            total = total.saturating_add(item_total);
            free = free.saturating_add(item_free);
        }
    }

    (total, free)
}

/// `GET /api/arr/health`
pub async fn health(State(state): State<AppState>) -> Result<Json<HealthListDto>, ApiError> {
    let admins = all_admins(&state)?;
    let mut items = Vec::new();
    for admin in &admins {
        for h in admin.health().await? {
            items.push(health_item_dto(h));
        }
    }
    Ok(Json(HealthListDto { items }))
}

fn health_item_dto(h: InstanceHealth) -> HealthItemDto {
    HealthItemDto {
        source: h.source,
        message: h.message,
        kind: h.kind,
    }
}

/// `GET /api/arr/status`
pub async fn status(
    State(state): State<AppState>,
) -> Result<Json<InstanceStatusListDto>, ApiError> {
    let admins = all_admins(&state)?;
    let mut items = Vec::new();
    for admin in &admins {
        let s = admin.status().await?;
        items.push(status_dto(s));
    }
    Ok(Json(InstanceStatusListDto { items }))
}

fn status_dto(s: InstanceStatus) -> InstanceStatusDto {
    InstanceStatusDto {
        version: s.version,
        build_time: s.build_time,
        os: s.os,
        branch: s.branch,
    }
}

/// `GET /api/arr/tasks`
pub async fn tasks(State(state): State<AppState>) -> Result<Json<TaskListDto>, ApiError> {
    let admins = all_admins(&state)?;
    let mut items = Vec::new();
    for admin in &admins {
        for t in admin.tasks().await? {
            items.push(task_dto(t));
        }
    }
    Ok(Json(TaskListDto { items }))
}

fn task_dto(t: ScheduledTask) -> ScheduledTaskDto {
    ScheduledTaskDto {
        name: t.name,
        interval: t.interval,
        last_execution: t.last_execution.map(|ts| ts.millis()),
        next_execution: t.next_execution.map(|ts| ts.millis()),
    }
}

/// `POST /api/arr/tasks/run`
pub async fn run_task(
    State(state): State<AppState>,
    ApiJson(body): ApiJson<RunTaskRequest>,
) -> Result<Json<AdminCommandDto>, ApiError> {
    let admins = all_admins(&state)?;
    let trimmed = body.task_name.trim();
    // Global scheduler tasks (`rss_sync`, `air_date_gates`, `release_gates`)
    // already sweep across both Radarr and Sonarr inside EmbeddedArrScheduler;
    // running them once avoids double-polling external RSS indexers.
    let is_global_task = matches!(trimmed, "rss_sync" | "air_date_gates" | "release_gates");
    let targets = if is_global_task {
        &admins[..admins.len().min(1)]
    } else {
        &admins[..]
    };
    let mut ids = Vec::new();
    for admin in targets {
        let ticket = admin.run_task(trimmed).await?;
        ids.push(ticket.0);
    }
    Ok(Json(AdminCommandDto { id: ids.join(",") }))
}

/// `POST /api/library/sync` — drops the cached lists and re-reads both
/// libraries, so the next page load sees fresh data (main's
/// `POST /api/media/sync`, folded in per the M7 parity audit).
pub async fn sync(State(state): State<AppState>) -> Result<Json<SyncResultDto>, ApiError> {
    let library = state.library()?;
    library.invalidate();
    let mut refreshed = 0usize;
    for kind in library.available() {
        let list_kind = match kind {
            LibraryKind::Sonarr => ListKind::Series,
            LibraryKind::Radarr => ListKind::Movies,
        };
        refreshed += library.list(list_kind, None).await?.len();
    }
    Ok(Json(SyncResultDto { refreshed }))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod disk_space_tests {
    use super::*;

    #[test]
    fn shared_volume_id_counts_once() {
        let items = vec![
            DiskSpaceDto {
                path: "/data/media/movies".to_owned(),
                free_space: 1_840_784_474_112,
                total_space: 6_570_251_649_024,
                volume_id: Some("dev:47".to_owned()),
            },
            DiskSpaceDto {
                path: "/data/media/tv".to_owned(),
                free_space: 1_840_784_474_112,
                total_space: 6_570_251_649_024,
                volume_id: Some("dev:47".to_owned()),
            },
        ];
        let (total, free) = deduplicate_disk_space(&items);
        assert_eq!(total, 6_570_251_649_024);
        assert_eq!(free, 1_840_784_474_112);
    }

    #[test]
    fn distinct_volume_ids_sum_even_when_equal_size() {
        let items = vec![
            DiskSpaceDto {
                path: "/mnt/pool-a/movies".to_owned(),
                free_space: 1_000,
                total_space: 6_000,
                volume_id: Some("dev:47".to_owned()),
            },
            DiskSpaceDto {
                path: "/mnt/pool-b/tv".to_owned(),
                free_space: 1_000,
                total_space: 6_000,
                volume_id: Some("dev:48".to_owned()),
            },
        ];
        let (total, free) = deduplicate_disk_space(&items);
        assert_eq!(total, 12_000);
        assert_eq!(free, 2_000);
    }

    #[cfg(unix)]
    #[test]
    fn sibling_dirs_share_real_volume_id() {
        let tmp = tempfile::TempDir::new().unwrap();
        let movies = tmp.path().join("movies");
        let tv = tmp.path().join("tv");
        std::fs::create_dir_all(&movies).unwrap();
        std::fs::create_dir_all(&tv).unwrap();

        let items = vec![
            disk_space_dto(DiskSpace {
                path: movies.to_string_lossy().into_owned(),
                free_space: 500,
                total_space: 1_000,
            }),
            disk_space_dto(DiskSpace {
                path: tv.to_string_lossy().into_owned(),
                free_space: 500,
                total_space: 1_000,
            }),
        ];
        assert!(items[0].volume_id.as_deref().is_some_and(|v| v.starts_with("dev:")));
        assert_eq!(items[0].volume_id, items[1].volume_id);
        let (total, free) = deduplicate_disk_space(&items);
        assert_eq!((total, free), (1_000, 500));
    }
}
