//! Actionable System Doctor (`GET /api/system/doctor` — ADR 0020 P0.4 & P0.1).
//!
//! Emits structured `OK` / `WARN` / `FAIL` diagnostics with exact remediation guidance:
//! 1. Hardlink filesystem mount topology (including Linux bind mounts).
//! 2. SQLite WAL storage safety (`/proc/mounts` network filesystem detection on `appdata_dir`).
//! 3. Write permissions & free-space thresholds (`< 2 GiB` fail, `< 10 GiB` warn).
//! 4. Metadata, search source, resolver, and push-alert plugin readiness.
//! 5. Native BitTorrent post-completion seeding & staging folder hygiene.

use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use axum::{extract::State, Json};
use flasharr_core::app::{
    dubbing::DubbingService, plugins::InstanceStatus, settings::LibrarySettings,
};
use flasharr_engine::DownloadSettings;
use flasharr_store::embedded_library::CatalogMediaKind;
use serde::Deserialize;

use crate::http::{
    dto::system_doctor::{
        DoctorCheckDto, DoctorStatusDto, DoctorSummaryDto, HostTelemetryDto, ProviderTelemetryDto,
        SeedingTorrentDto, SystemDoctorReportDto, SystemTelemetryDto,
    },
    error::{ApiError, ErrorCode},
    extract::ApiQuery,
    routes::system_logs::inspect_root_for_doctor,
    state::AppState,
};

const TWO_GIB: u64 = 2 * 1024 * 1024 * 1024;
const TEN_GIB: u64 = 10 * 1024 * 1024 * 1024;
const LIVE_PLUGIN_PROBE_TIMEOUT: Duration = Duration::from_secs(12);

/// Query flags for `GET /api/system/doctor`.
#[derive(Debug, Default, Deserialize)]
pub struct SystemDoctorQuery {
    /// When `true`, actively runs live health checks against enabled plugins
    /// and Dubarr V2 in parallel instead of reading cached statuses.
    #[serde(default)]
    pub live: bool,
}

/// `GET /api/system/doctor`
pub async fn doctor(
    State(state): State<AppState>,
    ApiQuery(query): ApiQuery<SystemDoctorQuery>,
) -> Result<Json<SystemDoctorReportDto>, ApiError> {
    let config = state.config()?;
    let downloads = config.settings.get::<DownloadSettings>().await?;
    let library = config.settings.get::<LibrarySettings>().await?;
    let appdata_dir = state
        .appdata_dir
        .clone()
        .unwrap_or_else(|| PathBuf::from("./appData"));

    let mut extra_roots: Vec<String> = Vec::new();
    let mut embedded_movie_roots: Vec<String> = Vec::new();
    let mut embedded_series_roots: Vec<String> = Vec::new();
    if let Some(repo) = &state.embedded_library {
        if let Ok(folders) = repo.list_root_folders(None).await {
            for f in folders {
                match f.kind {
                    CatalogMediaKind::Movie => embedded_movie_roots.push(f.path.clone()),
                    CatalogMediaKind::Series => embedded_series_roots.push(f.path.clone()),
                }
                extra_roots.push(f.path);
            }
        }
    }

    let dl_clone = downloads.clone();
    let lib_clone = library.clone();
    let mut checks = tokio::task::spawn_blocking(move || {
        let mut out = Vec::new();
        out.push(check_sqlite_mount(&appdata_dir));
        out.extend(check_storage_and_permissions(
            &dl_clone,
            &lib_clone,
            &embedded_movie_roots,
            &embedded_series_roots,
        ));
        out.push(check_hardlink_topology(&dl_clone, &lib_clone, &extra_roots));
        out.push(check_staging_hygiene(&dl_clone));
        out
    })
    .await
    .map_err(|_| ApiError::new(ErrorCode::Failed, "System Doctor filesystem probe failed."))?;

    checks.extend(check_providers(state.dubbing.as_deref(), config, query.live).await);
    checks.extend(check_circuit_breakers());

    let seeding: Vec<SeedingTorrentDto> = state
        .engine
        .as_ref()
        .map(|eng| {
            eng.seeding_snapshot()
                .into_iter()
                .map(|s| SeedingTorrentDto {
                    acquisition_id: s.acquisition_id,
                    uploaded_bytes: s.uploaded_bytes,
                    total_bytes: s.total_bytes,
                    ratio: s.ratio,
                    elapsed_secs: s.elapsed_secs,
                    ratio_goal: s.ratio_goal,
                    time_goal_minutes: s.time_goal_minutes,
                })
                .collect()
        })
        .unwrap_or_default();

    let mut ok = 0u32;
    let mut warn = 0u32;
    let mut fail = 0u32;
    for item in &checks {
        match item.status {
            DoctorStatusDto::Ok => ok += 1,
            DoctorStatusDto::Warn => warn += 1,
            DoctorStatusDto::Fail => fail += 1,
        }
    }
    let overall_status = if fail > 0 {
        DoctorStatusDto::Fail
    } else if warn > 0 {
        DoctorStatusDto::Warn
    } else {
        DoctorStatusDto::Ok
    };
    let checked_at_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_millis()).unwrap_or(0))
        .unwrap_or(0);

    let telemetry = collect_provider_telemetry();
    Ok(Json(SystemDoctorReportDto {
        overall_status,
        checked_at_ms,
        summary: DoctorSummaryDto { ok, warn, fail },
        seeding,
        checks,
        telemetry,
    }))
}

fn check_sqlite_mount(appdata_dir: &Path) -> DoctorCheckDto {
    let target = nearest_existing(appdata_dir);
    let fstype = detect_linux_fstype(&target);
    let unsafe_network_fs = fstype.as_deref().is_some_and(|fs| {
        matches!(
            fs.to_ascii_lowercase().as_str(),
            "nfs" | "nfs4" | "cifs" | "smb" | "smbfs" | "smb3" | "9p" | "fuse.sshfs"
        )
    });
    if unsafe_network_fs {
        let fs_name = fstype.unwrap_or_else(|| "network".to_owned());
        DoctorCheckDto {
            id: "sqlite-wal-fs".to_owned(),
            section: "Database".to_owned(),
            title: "SQLite WAL Storage Filesystem".to_owned(),
            status: DoctorStatusDto::Fail,
            message: format!(
                "AppData directory ({}) is mounted on network filesystem '{}', which can corrupt SQLite WAL shared-memory locks.",
                appdata_dir.display(),
                fs_name
            ),
            fix: Some(
                "Bind-mount /appData to a local SSD/NVMe host path (ext4, xfs, btrfs, or zfs) and keep only /data on NAS storage.".to_owned(),
            ),
            detail: Some(format!("Resolved mount target: {}", target.display())),
        }
    } else {
        let fs_label = fstype.unwrap_or_else(|| "local POSIX".to_owned());
        DoctorCheckDto {
            id: "sqlite-wal-fs".to_owned(),
            section: "Database".to_owned(),
            title: "SQLite WAL Storage Filesystem".to_owned(),
            status: DoctorStatusDto::Ok,
            message: format!(
                "AppData ({}) sits on safe local filesystem ({fs_label}).",
                appdata_dir.display()
            ),
            fix: None,
            detail: None,
        }
    }
}

fn check_storage_and_permissions(
    downloads: &DownloadSettings,
    library: &LibrarySettings,
    embedded_movie_roots: &[String],
    embedded_series_roots: &[String],
) -> Vec<DoctorCheckDto> {
    let resolved_movie_root = if !library.movies_root.trim().is_empty() {
        library.movies_root.trim()
    } else {
        embedded_movie_roots.first().map(|s| s.trim()).unwrap_or("")
    };
    let resolved_series_root = if !library.series_root.trim().is_empty() {
        library.series_root.trim()
    } else {
        embedded_series_roots
            .first()
            .map(|s| s.trim())
            .unwrap_or("")
    };
    let probes = [
        (
            "root-downloads",
            "Downloads Root",
            downloads.download_root.trim(),
        ),
        ("root-movies", "Movies Library Root", resolved_movie_root),
        ("root-series", "Series Library Root", resolved_series_root),
    ];
    let mut out = Vec::new();
    for (id, label, raw) in probes {
        if raw.is_empty() {
            out.push(DoctorCheckDto {
                id: id.to_owned(),
                section: "Storage".to_owned(),
                title: label.to_owned(),
                status: DoctorStatusDto::Warn,
                message: format!("{label} path is not configured yet."),
                fix: Some("Set an absolute container directory path in Settings -> Download Config or Library Ops -> Settings.".to_owned()),
                detail: None,
            });
            continue;
        }
        let info = inspect_root_for_doctor(id, label, raw);
        let probe_dir = Path::new(if info.resolved_path.is_empty() {
            raw
        } else {
            &info.resolved_path
        });
        let writable = can_write_dir(probe_dir);
        if !writable {
            out.push(DoctorCheckDto {
                id: id.to_owned(),
                section: "Storage".to_owned(),
                title: label.to_owned(),
                status: DoctorStatusDto::Fail,
                message: format!("{label} ({raw}) is not writable by the current Flasharr process."),
                fix: Some(format!(
                    "Ensure host directory ownership matches container PUID/PGID (`chown -R 911:911 {raw}`) and the Docker volume is not mounted `:ro`."
                )),
                detail: Some(format!("Probed ancestor: {}", probe_dir.display())),
            });
        } else if info.total_bytes > 0 && info.available_bytes < TWO_GIB {
            out.push(DoctorCheckDto {
                id: id.to_owned(),
                section: "Storage".to_owned(),
                title: label.to_owned(),
                status: DoctorStatusDto::Fail,
                message: format!(
                    "{label} ({raw}) is critically low on free space ({:.2} GiB remaining).",
                    info.available_bytes as f64 / (1024.0 * 1024.0 * 1024.0)
                ),
                fix: Some("Free disk capacity or relocate the root folder to a larger volume before starting multi-GiB transfers.".to_owned()),
                detail: None,
            });
        } else if info.total_bytes > 0 && info.available_bytes < TEN_GIB {
            out.push(DoctorCheckDto {
                id: id.to_owned(),
                section: "Storage".to_owned(),
                title: label.to_owned(),
                status: DoctorStatusDto::Warn,
                message: format!(
                    "{label} ({raw}) has less than 10 GiB available ({:.1} GiB free).",
                    info.available_bytes as f64 / (1024.0 * 1024.0 * 1024.0)
                ),
                fix: Some("Clear unneeded files or verify post-seed staging cleanup is enabled in Settings -> Download Config.".to_owned()),
                detail: None,
            });
        } else if !info.exists {
            let gib = info.available_bytes as f64 / (1024.0 * 1024.0 * 1024.0);
            out.push(DoctorCheckDto {
                id: id.to_owned(),
                section: "Storage".to_owned(),
                title: label.to_owned(),
                status: DoctorStatusDto::Warn,
                message: format!(
                    "{label} ({raw}) directory does not exist yet on writable mount ({}, {gib:.1} GiB available).",
                    probe_dir.display()
                ),
                fix: Some(format!(
                    "Create the folder (`mkdir -p {raw}`) or update the root folder path in Library Ops -> Settings."
                )),
                detail: Some(format!("Parent mount probed: {}", probe_dir.display())),
            });
        } else {
            let gib = info.available_bytes as f64 / (1024.0 * 1024.0 * 1024.0);
            out.push(DoctorCheckDto {
                id: id.to_owned(),
                section: "Storage".to_owned(),
                title: label.to_owned(),
                status: DoctorStatusDto::Ok,
                message: format!("{label} ({raw}) is writable with {gib:.1} GiB available."),
                fix: None,
                detail: None,
            });
        }
    }
    out
}

fn check_hardlink_topology(
    downloads: &DownloadSettings,
    library: &LibrarySettings,
    extra_roots: &[String],
) -> DoctorCheckDto {
    let dl_path = downloads.download_root.trim();
    let mut roots: Vec<_> = [&library.movies_root, &library.series_root]
        .into_iter()
        .chain(extra_roots)
        .map(|root| root.trim())
        .filter(|root| !root.is_empty())
        .collect();
    roots.sort_unstable();
    roots.dedup();
    let mut check = DoctorCheckDto {
        id: "hardlink-topology".to_owned(),
        section: "Mount Topology".to_owned(),
        title: "Instant Hardlink Volume Topology".to_owned(),
        status: DoctorStatusDto::Warn,
        message: "Configure download and library roots to check hardlink support.".to_owned(),
        fix: Some("Use one shared mount for downloads and library folders. Separate bind mounts prevent hardlinks even on the same disk.".to_owned()),
        detail: None,
    };
    if dl_path.is_empty() || roots.is_empty() {
        return check;
    }
    let mut mismatched = Vec::new();
    for root in roots {
        match crate::infra::same_filesystem(Path::new(dl_path), Path::new(root)) {
            Ok(true) => {}
            Ok(false) => mismatched.push(root),
            Err(error) => {
                check.message = format!("Cannot verify hardlink support: {}", error.message());
                return check;
            }
        }
    }
    if mismatched.is_empty() {
        check.status = DoctorStatusDto::Ok;
        check.message = format!("Downloads ({dl_path}) and library roots share a mount.");
        check.fix = None;
    } else {
        check.message = format!("Downloads ({dl_path}) and {} use separate mounts. Hardlink placement will copy files instead.", mismatched.join(", "));
    }
    check
}

fn check_staging_hygiene(downloads: &DownloadSettings) -> DoctorCheckDto {
    let dir = Path::new(downloads.download_root.trim());
    let subdirs = std::fs::read_dir(dir)
        .ok()
        .map(|entries| entries.flatten().filter(|e| e.path().is_dir()).count())
        .unwrap_or(0);
    let policy = format!(
        "Seed ratio goal: {:.2}x · Seed time limit: {}m · Post-seed staging cleanup: {}",
        downloads.seed_ratio_limit,
        downloads.seed_time_minutes,
        if downloads.cleanup_staging_on_seed_stop {
            "enabled"
        } else {
            "disabled"
        }
    );
    if !downloads.cleanup_staging_on_seed_stop && subdirs > 15 {
        DoctorCheckDto {
            id: "bt-staging-hygiene".to_owned(),
            section: "Downloader".to_owned(),
            title: "BitTorrent Seeding & Staging Lifecycle".to_owned(),
            status: DoctorStatusDto::Warn,
            message: format!(
                "{subdirs} staging subdirectories exist in {} while post-seed staging cleanup is disabled.",
                downloads.download_root
            ),
            fix: Some("Enable 'Auto-clean staging folder after seeding' in Settings -> Download Config.".to_owned()),
            detail: Some(policy),
        }
    } else {
        DoctorCheckDto {
            id: "bt-staging-hygiene".to_owned(),
            section: "Downloader".to_owned(),
            title: "BitTorrent Seeding & Staging Lifecycle".to_owned(),
            status: DoctorStatusDto::Ok,
            message: format!("Native BitTorrent seeding lifecycle configured ({subdirs} active/retained folders in staging)."),
            fix: None,
            detail: Some(policy),
        }
    }
}

async fn check_providers(
    dubbing: Option<&DubbingService>,
    config: &crate::http::state::ConfigServices,
    live: bool,
) -> Vec<DoctorCheckDto> {
    let mut out = Vec::new();
    let meta_count = config.registry.metadata_providers().len();
    if meta_count == 0 {
        out.push(DoctorCheckDto {
            id: "providers-metadata".to_owned(),
            section: "Integrations".to_owned(),
            title: "Metadata Providers (TMDB / TheTVDB)".to_owned(),
            status: DoctorStatusDto::Fail,
            message: "No enabled TMDB or TheTVDB metadata provider is configured.".to_owned(),
            fix: Some("Add a TMDB API key under Settings -> General -> Metadata Providers so Discover, Trailers, and Library matching work.".to_owned()),
            detail: None,
        });
    } else {
        out.push(DoctorCheckDto {
            id: "providers-metadata".to_owned(),
            section: "Integrations".to_owned(),
            title: "Metadata Providers (TMDB / TheTVDB)".to_owned(),
            status: DoctorStatusDto::Ok,
            message: format!("{meta_count} metadata provider(s) active."),
            fix: None,
            detail: None,
        });
    }

    let search_count = config.registry.search_sources().len();
    let resolver_count = config.registry.link_resolvers().len();
    if search_count == 0 && resolver_count == 0 {
        out.push(DoctorCheckDto {
            id: "providers-acquisition".to_owned(),
            section: "Integrations".to_owned(),
            title: "Indexers & VIP / Debrid Resolvers".to_owned(),
            status: DoctorStatusDto::Warn,
            message: "No external indexers or VIP/debrid resolvers are enabled beyond the local Fshare catalog.".to_owned(),
            fix: Some("Configure Fshare VIP / TorBox under Settings -> Accounts or enable public trackers / Torznab under Settings -> Sources.".to_owned()),
            detail: None,
        });
    } else {
        out.push(DoctorCheckDto {
            id: "providers-acquisition".to_owned(),
            section: "Integrations".to_owned(),
            title: "Indexers & VIP / Debrid Resolvers".to_owned(),
            status: DoctorStatusDto::Ok,
            message: format!(
                "{search_count} search source(s) and {resolver_count} VIP/debrid resolver(s) active."
            ),
            fix: None,
            detail: None,
        });
    }

    let ((statuses, plugins_timed_out), dubbing_check) = tokio::join!(
        fetch_plugin_statuses(config, live),
        check_dubbing_provider(dubbing, live),
    );

    if let Some(check) = dubbing_check {
        out.push(check);
    }

    out.push(build_plugin_health_check(statuses, live, plugins_timed_out));
    out
}

async fn fetch_plugin_statuses(
    config: &crate::http::state::ConfigServices,
    live: bool,
) -> (Vec<InstanceStatus>, bool) {
    if !live {
        return (config.plugins.statuses().await.unwrap_or_default(), false);
    }
    match tokio::time::timeout(LIVE_PLUGIN_PROBE_TIMEOUT, config.plugins.check_all_now()).await {
        Ok(res) => (res.unwrap_or_default(), false),
        Err(_) => (config.plugins.statuses().await.unwrap_or_default(), true),
    }
}

fn build_plugin_health_check(
    statuses: Vec<InstanceStatus>,
    live: bool,
    timed_out: bool,
) -> DoctorCheckDto {
    let enabled: Vec<InstanceStatus> = statuses.into_iter().filter(|inst| inst.enabled).collect();
    if enabled.is_empty() {
        return DoctorCheckDto {
            id: "providers-health".to_owned(),
            section: "Integrations".to_owned(),
            title: "Live Plugin Health Monitor".to_owned(),
            status: DoctorStatusDto::Ok,
            message: "No external plugin instances are enabled.".to_owned(),
            fix: None,
            detail: None,
        };
    }

    let mut unhealthy_count = 0usize;
    let mut summary_lines = Vec::with_capacity(enabled.len());
    for inst in &enabled {
        let line = match &inst.last {
            Some(check) => {
                let latency_suffix = check
                    .status
                    .latency_ms
                    .map(|ms| format!(" ({ms}ms)"))
                    .unwrap_or_default();
                if check.status.healthy {
                    format!("{} ({}): OK{latency_suffix}", inst.name, inst.plugin)
                } else {
                    unhealthy_count += 1;
                    format!(
                        "{} ({}): FAIL - {}{latency_suffix}",
                        inst.name, inst.plugin, check.status.message
                    )
                }
            }
            None => format!("{} ({}): pending", inst.name, inst.plugin),
        };
        summary_lines.push(line);
    }

    let mut detail = summary_lines.join(" | ");
    if timed_out {
        detail =
            format!("Outer live probe timeout (12s) reached; showing latest results. {detail}");
    }

    if unhealthy_count > 0 || timed_out {
        let message = if unhealthy_count > 0 {
            format!("{unhealthy_count} configured integration(s) reported degraded health.")
        } else {
            "Live plugin health probe timed out before all integrations finished.".to_owned()
        };
        DoctorCheckDto {
            id: "providers-health".to_owned(),
            section: "Integrations".to_owned(),
            title: "Live Plugin Health Monitor".to_owned(),
            status: DoctorStatusDto::Warn,
            message,
            fix: Some("Inspect failing credentials or network reachability in Settings -> Accounts / Sources / Integrations.".to_owned()),
            detail: Some(detail),
        }
    } else {
        let count = enabled.len();
        let message = if live {
            format!("Live probe passed for {count} enabled integration(s).")
        } else {
            format!("All {count} monitored plugin instance(s) passed their latest health check.")
        };
        DoctorCheckDto {
            id: "providers-health".to_owned(),
            section: "Integrations".to_owned(),
            title: "Live Plugin Health Monitor".to_owned(),
            status: DoctorStatusDto::Ok,
            message,
            fix: None,
            detail: Some(detail),
        }
    }
}

async fn check_dubbing_provider(
    dubbing: Option<&DubbingService>,
    live: bool,
) -> Option<DoctorCheckDto> {
    let service = dubbing?;
    let cfg = service.get_config().await.ok()?;
    if !cfg.enabled {
        return None;
    }
    if !cfg.api_key_set {
        return Some(DoctorCheckDto {
            id: "providers-dubbing".to_owned(),
            section: "Integrations".to_owned(),
            title: "Dubarr V2 Service".to_owned(),
            status: DoctorStatusDto::Warn,
            message: "Dubarr V2 is enabled but DUBBING_API_KEY is not configured.".to_owned(),
            fix: Some("Add DUBBING_API_KEY in Settings -> Integrations -> Dubarr V2.".to_owned()),
            detail: None,
        });
    }
    if !live {
        return Some(DoctorCheckDto {
            id: "providers-dubbing".to_owned(),
            section: "Integrations".to_owned(),
            title: "Dubarr V2 Service".to_owned(),
            status: DoctorStatusDto::Ok,
            message: "Dubarr V2 integration is enabled and configured.".to_owned(),
            fix: None,
            detail: Some(format!(
                "Endpoint: {} (click Re-run probes for a live reachability check)",
                cfg.url
            )),
        });
    }
    let started = Instant::now();
    match service.health().await {
        Ok(res) if (200..300).contains(&res.status) => {
            let ms = started.elapsed().as_millis();
            Some(DoctorCheckDto {
                id: "providers-dubbing".to_owned(),
                section: "Integrations".to_owned(),
                title: "Dubarr V2 Service".to_owned(),
                status: DoctorStatusDto::Ok,
                message: format!("Dubarr V2 live health check passed ({ms}ms)."),
                fix: None,
                detail: Some(format!("Endpoint: {}", cfg.url)),
            })
        }
        Ok(res) => Some(DoctorCheckDto {
            id: "providers-dubbing".to_owned(),
            section: "Integrations".to_owned(),
            title: "Dubarr V2 Service".to_owned(),
            status: DoctorStatusDto::Warn,
            message: "Dubarr V2 live health check failed.".to_owned(),
            fix: Some("Verify Dubarr V2 URL, service status, and DUBBING_API_KEY in Settings -> Integrations.".to_owned()),
            detail: Some(format!("Endpoint: {} (HTTP {})", cfg.url, res.status)),
        }),
        Err(err) => Some(DoctorCheckDto {
            id: "providers-dubbing".to_owned(),
            section: "Integrations".to_owned(),
            title: "Dubarr V2 Service".to_owned(),
            status: DoctorStatusDto::Warn,
            message: "Dubarr V2 live health check failed.".to_owned(),
            fix: Some("Verify Dubarr V2 URL, service status, and DUBBING_API_KEY in Settings -> Integrations.".to_owned()),
            detail: Some(format!("Endpoint: {} ({})", cfg.url, err.message())),
        }),
    }
}

fn nearest_existing(target: &Path) -> PathBuf {
    if std::fs::metadata(target).is_ok() {
        return target.to_path_buf();
    }
    let mut cursor = target.parent();
    while let Some(cand) = cursor {
        if !cand.as_os_str().is_empty() && std::fs::metadata(cand).is_ok() {
            return cand.to_path_buf();
        }
        cursor = cand.parent();
    }
    PathBuf::from("/")
}

fn can_write_dir(dir: &Path) -> bool {
    let Ok(meta) = std::fs::metadata(dir) else {
        return false;
    };
    if !meta.is_dir() || meta.permissions().readonly() {
        return false;
    }
    let probe_name = format!(
        ".flasharr-doctor-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    );
    let probe_path = dir.join(probe_name);
    match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe_path)
    {
        Ok(_) => {
            let _ = std::fs::remove_file(&probe_path);
            true
        }
        Err(_) => false,
    }
}

fn detect_linux_fstype(target: &Path) -> Option<String> {
    let canonical = std::fs::canonicalize(target).unwrap_or_else(|_| target.to_path_buf());
    let target_str = canonical.to_string_lossy();
    let mounts = std::fs::read_to_string("/proc/mounts").ok()?;
    let mut best_mount_len = 0usize;
    let mut best_fs: Option<String> = None;
    for line in mounts.lines() {
        let mut parts = line.split_whitespace();
        let (Some(_dev), Some(raw_mount), Some(fs_type)) =
            (parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        let mount_point = raw_mount.replace("\\040", " ");
        let matches = if mount_point == "/" {
            true
        } else {
            target_str == mount_point
                || target_str
                    .strip_prefix(&mount_point)
                    .is_some_and(|rest| rest.starts_with('/'))
        };
        if matches && mount_point.len() >= best_mount_len {
            best_mount_len = mount_point.len();
            best_fs = Some(fs_type.to_owned());
        }
    }
    best_fs
}

///  — provider/host circuit-breaker & egress telemetry (ADR-0021).
pub async fn telemetry() -> Json<SystemTelemetryDto> {
    let reg = flasharr_providers::common::circuit_breaker::ProviderTelemetryRegistry::global();
    let providers = collect_provider_telemetry();
    let hosts = reg
        .snapshot_hosts()
        .into_iter()
        .map(|h| HostTelemetryDto {
            host: h.host,
            requests: h.requests,
            http403: h.http403,
            http502: h.http502,
            other_errors: h.other_errors,
            cooling: h.cooling,
            cooldown_remaining_secs: h.cooldown_remaining_secs,
        })
        .collect();
    let vpn_proxy_configured = flasharr_providers::common::http::vpn_proxy_url_from_env().is_some();
    let egress_tag = flasharr_providers::common::http::egress_tag(
        &flasharr_providers::common::http::EgressRoute::Direct,
    );
    Json(SystemTelemetryDto {
        providers,
        hosts,
        vpn_proxy_configured,
        egress_tag,
    })
}

fn collect_provider_telemetry() -> Vec<ProviderTelemetryDto> {
    flasharr_providers::common::circuit_breaker::ProviderTelemetryRegistry::global()
        .snapshot_providers()
        .into_iter()
        .map(|p| ProviderTelemetryDto {
            provider: p.provider,
            requests: p.requests,
            hits: p.hits,
            misses: p.misses,
            hit_rate: p.hit_rate,
            p50_ms: p.p50_ms,
            p95_ms: p.p95_ms,
            http403: p.http403,
            http502: p.http502,
            timeouts: p.timeouts,
            other_errors: p.other_errors,
            cooling: p.cooling,
            cooldown_remaining_secs: p.cooldown_remaining_secs,
        })
        .collect()
}

fn check_circuit_breakers() -> Vec<DoctorCheckDto> {
    let cooling: Vec<ProviderTelemetryDto> = collect_provider_telemetry()
        .into_iter()
        .filter(|p| p.cooling)
        .collect();
    if cooling.is_empty() {
        return Vec::new();
    }
    let detail = cooling
        .iter()
        .map(|p| {
            format!(
                "{} (cooldown {}s, 403={}, 502={}, timeouts={})",
                p.provider, p.cooldown_remaining_secs, p.http403, p.http502, p.timeouts
            )
        })
        .collect::<Vec<_>>()
        .join("; ");
    vec![DoctorCheckDto {
        id: "providers-circuit-breaker".to_owned(),
        section: "Providers".to_owned(),
        title: "Provider Circuit Breakers".to_owned(),
        status: DoctorStatusDto::Warn,
        message: format!("{} provider(s) currently cooling down.", cooling.len()),
        fix: Some(
            "Inspect GET /api/system/telemetry or wait for the automatic cooldown to expire."
                .to_owned(),
        ),
        detail: Some(detail),
    }]
}

#[cfg(test)]
mod tests {
    use std::sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    };

    use async_trait::async_trait;
    use flasharr_core::{
        app::{
            events::EventBus,
            plugins::{
                HealthMonitor, InstanceConfig, PluginDescriptor, PluginFactory, PluginInstance,
                PluginService, PluginServiceParts,
            },
            registry::Registry,
            settings::SettingsService,
        },
        domain::{time::Timestamp, CoreError},
        ports::{PluginInstanceRecord, PluginInstanceRepo, ProviderHealth, ProviderStatus},
        testing::{
            FakeClock, InMemoryPluginInstanceRepo, InMemorySecretStore, InMemorySettingsRepo,
            SequentialIds,
        },
    };
    use serde_json::Map;

    use super::*;
    use crate::http::state::ConfigServices;

    struct CountingHealth {
        calls: Arc<AtomicUsize>,
        healthy: bool,
        message: &'static str,
        latency_ms: u64,
    }

    #[async_trait]
    impl ProviderHealth for CountingHealth {
        async fn check(&self) -> ProviderStatus {
            self.calls.fetch_add(1, Ordering::SeqCst);
            ProviderStatus {
                healthy: self.healthy,
                message: self.message.to_owned(),
                latency_ms: Some(self.latency_ms),
            }
        }
    }

    struct CountingFactory {
        calls: Arc<AtomicUsize>,
        healthy: bool,
        message: &'static str,
        latency_ms: u64,
    }

    impl PluginFactory for CountingFactory {
        fn build(&self, _config: &InstanceConfig) -> Result<PluginInstance, CoreError> {
            Ok(PluginInstance::health_only(Arc::new(CountingHealth {
                calls: Arc::clone(&self.calls),
                healthy: self.healthy,
                message: self.message,
                latency_ms: self.latency_ms,
            })))
        }
    }

    async fn make_config_services(
        calls: Arc<AtomicUsize>,
        healthy: bool,
        message: &'static str,
        latency_ms: u64,
    ) -> Arc<ConfigServices> {
        let bus = Arc::new(EventBus::new(16, 16));
        let clock = Arc::new(FakeClock::new(Timestamp(1_000)));
        let settings = Arc::new(SettingsService::new(
            Arc::new(InMemorySettingsRepo::default()),
            Arc::clone(&bus),
        ));
        let repo = Arc::new(InMemoryPluginInstanceRepo::default());
        let secrets = Arc::new(InMemorySecretStore::default());
        repo.upsert(&PluginInstanceRecord {
            id: "inst-1".to_owned(),
            plugin: "probe-test".to_owned(),
            name: "Probe One".to_owned(),
            enabled: true,
            settings_json: "{}".to_owned(),
            created_at: Timestamp(1),
            updated_at: Timestamp(1),
        })
        .await
        .expect("insert plugin record");

        let descriptor = PluginDescriptor {
            plugin: "probe-test",
            name: "Probe Test",
            ports: Vec::new(),
            fields: Vec::new(),
            factory: Arc::new(CountingFactory {
                calls,
                healthy,
                message,
                latency_ms,
            }),
        };
        let registry = Arc::new(Registry::new(
            vec![descriptor],
            Arc::clone(&repo) as Arc<dyn PluginInstanceRepo>,
            Arc::clone(&secrets) as Arc<dyn flasharr_core::ports::SecretStore>,
        ));
        registry
            .load_all()
            .await
            .expect("load plugin into registry");
        let health = Arc::new(HealthMonitor::new(
            Arc::clone(&registry),
            Arc::clone(&bus),
            Arc::clone(&clock) as Arc<dyn flasharr_core::ports::Clock>,
        ));
        let plugins = Arc::new(PluginService::new(PluginServiceParts {
            registry: Arc::clone(&registry),
            repo: Arc::clone(&repo) as Arc<dyn PluginInstanceRepo>,
            secrets: Arc::clone(&secrets) as Arc<dyn flasharr_core::ports::SecretStore>,
            bus: Arc::clone(&bus),
            clock: Arc::clone(&clock) as Arc<dyn flasharr_core::ports::Clock>,
            ids: Arc::new(SequentialIds::new("p")),
            health: Arc::clone(&health),
        }));
        let _ = Map::<String, serde_json::Value>::new();
        Arc::new(ConfigServices {
            settings,
            plugins,
            health,
            secrets: Arc::clone(&secrets) as Arc<dyn flasharr_core::ports::SecretStore>,
            bus,
            registry,
        })
    }

    #[tokio::test]
    async fn cached_mode_skips_live_check_and_live_mode_executes_plugin_health() {
        let calls = Arc::new(AtomicUsize::new(0));
        let config = make_config_services(Arc::clone(&calls), true, "ok", 42).await;

        let cached_checks = check_providers(None, &config, false).await;
        assert_eq!(calls.load(Ordering::SeqCst), 0);
        let cached_health = cached_checks
            .iter()
            .find(|c| c.id == "providers-health")
            .expect("providers-health check");
        assert_eq!(cached_health.status, DoctorStatusDto::Ok);
        assert!(cached_health
            .detail
            .as_deref()
            .unwrap_or_default()
            .contains("pending"));

        let live_checks = check_providers(None, &config, true).await;
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        let live_health = live_checks
            .iter()
            .find(|c| c.id == "providers-health")
            .expect("providers-health check");
        assert_eq!(live_health.status, DoctorStatusDto::Ok);
        assert_eq!(
            live_health.message,
            "Live probe passed for 1 enabled integration(s)."
        );
        assert!(live_health
            .detail
            .as_deref()
            .unwrap_or_default()
            .contains("Probe One (probe-test): OK (42ms)"));
    }

    #[tokio::test]
    async fn live_mode_reports_unhealthy_plugin_and_latency() {
        let calls = Arc::new(AtomicUsize::new(0));
        let config =
            make_config_services(Arc::clone(&calls), false, "connection refused", 180).await;

        let checks = check_providers(None, &config, true).await;
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        let health = checks
            .iter()
            .find(|c| c.id == "providers-health")
            .expect("providers-health check");
        assert_eq!(health.status, DoctorStatusDto::Warn);
        assert_eq!(
            health.message,
            "1 configured integration(s) reported degraded health."
        );
        let detail = health.detail.as_deref().unwrap_or_default();
        assert!(detail.contains("Probe One (probe-test): FAIL - connection refused (180ms)"));
    }
}
