//! `GET /api/system/logs` and `GET /api/system/storage`.
//!
//! Both routes require an authenticated session (neither is in `PUBLIC_ROUTES`).

use std::{
    path::{Path, PathBuf},
    process::Command,
};

use axum::{extract::State, Json};
use flasharr_core::app::settings::LibrarySettings;
use flasharr_engine::DownloadSettings;

use crate::{
    bootstrap::log_buffer::{LogSeverity, DEFAULT_LOG_CAPACITY, DEFAULT_LOG_QUERY_LIMIT},
    http::{
        dto::system_logs::{LogEntryDto, StoragePathDto, SystemLogsQuery},
        error::{ApiError, ErrorCode},
        extract::ApiQuery,
        state::AppState,
    },
};

/// Returns recent entries from the server's in-memory log ring buffer.
pub async fn logs(
    State(state): State<AppState>,
    ApiQuery(query): ApiQuery<SystemLogsQuery>,
) -> Result<Json<Vec<LogEntryDto>>, ApiError> {
    if query.limit == Some(0) {
        return Ok(Json(Vec::new()));
    }

    let min_level = match query.level.as_deref().map(str::trim) {
        None | Some("") => None,
        Some(raw) if raw.eq_ignore_ascii_case("ALL") => None,
        Some(raw) => Some(LogSeverity::parse(raw).ok_or_else(|| {
            ApiError::bad_request("level must be one of ERROR, WARN, INFO, or DEBUG.")
        })?),
    };

    let limit = query.limit.map_or(DEFAULT_LOG_QUERY_LIMIT, |value| {
        usize::try_from(value)
            .unwrap_or(DEFAULT_LOG_CAPACITY)
            .clamp(1, DEFAULT_LOG_CAPACITY)
    });

    let items = state
        .log_buffer
        .query(min_level, limit, query.search.as_deref())
        .into_iter()
        .map(LogEntryDto::from)
        .collect();

    Ok(Json(items))
}

/// Inspects filesystem capacity for `download_root`, `movies_root`, and `series_root`.
///
/// Directories that do not exist yet fall back to their nearest existing ancestor
/// so storage bars work before the first download creates subfolders.
pub async fn storage(State(state): State<AppState>) -> Result<Json<Vec<StoragePathDto>>, ApiError> {
    let settings = &state.config()?.settings;
    let downloads = settings.get::<DownloadSettings>().await?;
    let library = settings.get::<LibrarySettings>().await?;

    let roots = vec![
        ("download_root", "Downloads", downloads.download_root),
        ("movies_root", "Movies", library.movies_root),
        ("series_root", "Series", library.series_root),
    ];

    let items = tokio::task::spawn_blocking(move || {
        roots
            .into_iter()
            .map(|(key, label, raw_path)| inspect_root(key, label, &raw_path))
            .collect::<Vec<_>>()
    })
    .await
    .map_err(|_| ApiError::new(ErrorCode::Failed, "Storage inspection task failed."))?;

    Ok(Json(items))
}

pub(crate) fn inspect_root_for_doctor(key: &str, label: &str, raw_path: &str) -> StoragePathDto {
    inspect_root(key, label, raw_path)
}

fn inspect_root(key: &str, label: &str, raw_path: &str) -> StoragePathDto {
    let trimmed = raw_path.trim();
    if trimmed.is_empty() {
        return StoragePathDto {
            key: key.to_owned(),
            label: label.to_owned(),
            path: String::new(),
            resolved_path: String::new(),
            configured: false,
            exists: false,
            total_bytes: 0,
            free_bytes: 0,
            available_bytes: 0,
        };
    }

    let target = Path::new(trimmed);
    let (exists, ancestor) = nearest_existing_ancestor(target);
    let (resolved_path, total_bytes, free_bytes, available_bytes) = match ancestor {
        Some(probe) => {
            let (total, free, avail) = stat_filesystem(&probe).unwrap_or((0, 0, 0));
            (probe.to_string_lossy().into_owned(), total, free, avail)
        }
        None => (String::new(), 0, 0, 0),
    };

    StoragePathDto {
        key: key.to_owned(),
        label: label.to_owned(),
        path: trimmed.to_owned(),
        resolved_path,
        configured: true,
        exists,
        total_bytes,
        free_bytes,
        available_bytes,
    }
}

fn nearest_existing_ancestor(target: &Path) -> (bool, Option<PathBuf>) {
    if std::fs::metadata(target).is_ok() {
        return (true, Some(target.to_path_buf()));
    }
    let mut cursor = target.parent();
    while let Some(candidate) = cursor {
        if !candidate.as_os_str().is_empty() && std::fs::metadata(candidate).is_ok() {
            return (false, Some(candidate.to_path_buf()));
        }
        cursor = candidate.parent();
    }
    if std::fs::metadata(Path::new("/")).is_ok() {
        (false, Some(PathBuf::from("/")))
    } else {
        (false, None)
    }
}

fn stat_filesystem(path: &Path) -> Option<(u64, u64, u64)> {
    // Prefer exact 1-byte GNU coreutils blocks (`df -B1 -P`), falling back to
    // universal POSIX 1024-byte blocks (`df -kP`) on BusyBox/BSD/macOS.
    run_df(path, &["-B1", "-P"], 1).or_else(|| run_df(path, &["-kP"], 1_024))
}

fn run_df(path: &Path, flags: &[&str], block_size: u64) -> Option<(u64, u64, u64)> {
    let output = Command::new("df")
        .env("LC_ALL", "C")
        .args(flags)
        .arg(path)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    parse_df_posix(&stdout, block_size)
}

fn parse_df_posix(stdout: &str, block_size: u64) -> Option<(u64, u64, u64)> {
    let line = stdout.lines().skip(1).find(|row| !row.trim().is_empty())?;
    let tokens: Vec<&str> = line.split_whitespace().collect();
    if tokens.len() < 5 {
        return None;
    }
    let cap_idx = (4..tokens.len()).find(|&idx| {
        let cap = tokens[idx];
        (cap.ends_with('%') || cap == "-")
            && tokens[idx - 3].parse::<u64>().is_ok()
            && tokens[idx - 2].parse::<u64>().is_ok()
            && tokens[idx - 1].parse::<u64>().is_ok()
    })?;

    let total = tokens[cap_idx - 3]
        .parse::<u64>()
        .ok()?
        .saturating_mul(block_size);
    let used = tokens[cap_idx - 2]
        .parse::<u64>()
        .ok()?
        .saturating_mul(block_size);
    let available = tokens[cap_idx - 1]
        .parse::<u64>()
        .ok()?
        .saturating_mul(block_size);
    let free = total.saturating_sub(used).max(available);

    Some((total, free, available))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use std::sync::Arc;

    use async_trait::async_trait;
    use axum::{
        body::{to_bytes, Body},
        http::{header, Request, StatusCode},
    };
    use flasharr_store::SecretKey;
    use tempfile::TempDir;
    use tower::ServiceExt;

    use super::*;
    use crate::{
        bootstrap::{
            log_buffer::{LogBuffer, LogEntry},
            wiring::config_services,
        },
        http::{
            api_router,
            auth_layer::{SessionUser, SessionValidator},
        },
    };

    struct AcceptCookie;

    #[async_trait]
    impl SessionValidator for AcceptCookie {
        async fn validate(&self, token: &str) -> Option<SessionUser> {
            (token == "valid-session").then_some(SessionUser {
                user_id: 1,
                role: flasharr_core::ports::UserRole::Admin,
            })
        }
    }

    async fn authed_get(state: AppState, uri: &str) -> (StatusCode, Vec<u8>) {
        let request = Request::get(uri)
            .header(header::COOKIE, "flasharr_session=valid-session")
            .body(Body::empty())
            .unwrap();
        let response = api_router(state).oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), 1024 * 1024).await.unwrap();
        (status, bytes.to_vec())
    }

    #[test]
    fn parse_df_handles_spaces_in_filesystem_and_mount_point() {
        let sample = "Filesystem 1024-blocks Used Available Capacity Mounted on\n\
                      my pool/media 100000 25000 70000 26% /mnt/Media Drive\n";
        let (total, free, available) = parse_df_posix(sample, 1_024).unwrap();
        assert_eq!(total, 100_000 * 1_024);
        assert_eq!(free, 75_000 * 1_024);
        assert_eq!(available, 70_000 * 1_024);
    }

    #[tokio::test]
    async fn system_logs_endpoint_filters_and_rejects_bad_levels() {
        let buffer = Arc::new(LogBuffer::with_capacity(10));
        buffer.push(LogEntry {
            timestamp_ms: 1_000,
            level: LogSeverity::Info,
            target: "flasharr_server::main".to_owned(),
            message: "flasharr listening on 0.0.0.0:8484".to_owned(),
        });
        buffer.push(LogEntry {
            timestamp_ms: 2_000,
            level: LogSeverity::Warn,
            target: "flasharr_providers::fshare".to_owned(),
            message: "retrying with Bearer secret_jwt_token".to_owned(),
        });
        buffer.push(LogEntry {
            timestamp_ms: 3_000,
            level: LogSeverity::Error,
            target: "flasharr_engine::runner".to_owned(),
            message: "upstream reset connection".to_owned(),
        });

        let state = AppState::new(Arc::new(AcceptCookie), Vec::new()).with_log_buffer(buffer);

        let (status, body) =
            authed_get(state.clone(), "/api/system/logs?level=WARN&limit=10").await;
        assert_eq!(status, StatusCode::OK);
        let items: Vec<LogEntryDto> = serde_json::from_slice(&body).unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].level, "WARN");
        assert!(items[0].message.contains("Bearer [REDACTED]"));
        assert!(!items[0].message.contains("secret_jwt_token"));
        assert_eq!(items[1].level, "ERROR");

        let (status, body) =
            authed_get(state.clone(), "/api/system/logs?search=fshare&limit=5").await;
        assert_eq!(status, StatusCode::OK);
        let searched: Vec<LogEntryDto> = serde_json::from_slice(&body).unwrap();
        assert_eq!(searched.len(), 1);
        assert_eq!(searched[0].target, "flasharr_providers::fshare");

        let (bad_status, _) = authed_get(state, "/api/system/logs?level=INVALID").await;
        assert_eq!(bad_status, StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn system_storage_endpoint_handles_existing_missing_and_unconfigured_roots() {
        let dir = TempDir::new().unwrap();
        let existing_dl = dir.path().join("downloads");
        std::fs::create_dir_all(&existing_dl).unwrap();
        let uncreated_movies = dir.path().join("future/movies/4k");

        let key = SecretKey::load(dir.path()).unwrap();
        let services = Arc::new(config_services(dir.path(), key, false).await.unwrap());
        services
            .settings
            .set(DownloadSettings {
                download_root: existing_dl.to_string_lossy().into_owned(),
                ..DownloadSettings::default()
            })
            .await
            .unwrap();
        services
            .settings
            .set(LibrarySettings {
                movies_root: uncreated_movies.to_string_lossy().into_owned(),
                series_root: String::new(),
                ..LibrarySettings::default()
            })
            .await
            .unwrap();

        let state = AppState::new(Arc::new(AcceptCookie), Vec::new()).with_config(services);
        let (status, body) = authed_get(state, "/api/system/storage").await;
        assert_eq!(status, StatusCode::OK);

        let entries: Vec<StoragePathDto> = serde_json::from_slice(&body).unwrap();
        assert_eq!(entries.len(), 3);

        let dl = &entries[0];
        assert_eq!(dl.key, "download_root");
        assert!(dl.configured);
        assert!(dl.exists);
        assert_eq!(dl.resolved_path, existing_dl.to_string_lossy());
        assert!(dl.total_bytes > 0);
        assert!(dl.available_bytes > 0);
        assert!(dl.free_bytes >= dl.available_bytes);

        let movies = &entries[1];
        assert_eq!(movies.key, "movies_root");
        assert!(movies.configured);
        assert!(!movies.exists);
        assert_eq!(movies.resolved_path, dir.path().to_string_lossy());
        assert!(movies.total_bytes > 0);
        assert!(movies.available_bytes > 0);

        let series = &entries[2];
        assert_eq!(series.key, "series_root");
        assert!(!series.configured);
        assert!(!series.exists);
        assert_eq!(series.total_bytes, 0);
    }
}
