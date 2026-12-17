//! Actionable System Doctor (`GET /api/system/doctor` — ADR 0020 P0.4 & P0.1).
//!
//! Emits structured `OK` / `WARN` / `FAIL` diagnostics with exact remediation guidance:
//! 1. Hardlink filesystem mount topology (`st_dev` across `download_root` and library roots).
//! 2. SQLite WAL storage safety (`/proc/mounts` network filesystem detection on `appdata_dir`).
//! 3. Write permissions & free-space thresholds (`< 2 GiB` fail, `< 10 GiB` warn).
//! 4. Metadata, search source, resolver, and push-alert plugin readiness.
//! 5. Native BitTorrent post-completion seeding & staging folder hygiene.

use std::path::{Path, PathBuf};

use axum::{extract::State, Json};
use flasharr_core::{app::settings::LibrarySettings, ports::LinkKind};
use flasharr_engine::DownloadSettings;
use flasharr_store::embedded_library::CatalogMediaKind;

use crate::http::{
    dto::system_doctor::{
        DoctorCheckDto, DoctorStatusDto, DoctorSummaryDto, SeedingTorrentDto, SystemDoctorReportDto,
    },
    error::{ApiError, ErrorCode},
    routes::system_logs::inspect_root_for_doctor,
    state::AppState,
};

const TWO_GIB: u64 = 2 * 1024 * 1024 * 1024;
const TEN_GIB: u64 = 10 * 1024 * 1024 * 1024;

/// `GET /api/system/doctor`
pub async fn doctor(
    State(state): State<AppState>,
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

    checks.extend(check_providers(config).await);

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

    Ok(Json(SystemDoctorReportDto {
        overall_status,
        checked_at_ms,
        summary: DoctorSummaryDto { ok, warn, fail },
        seeding,
        checks,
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
    if dl_path.is_empty() {
        return DoctorCheckDto {
            id: "hardlink-topology".to_owned(),
            section: "Mount Topology".to_owned(),
            title: "Instant Hardlink Volume Topology".to_owned(),
            status: DoctorStatusDto::Warn,
            message: "Download root is unconfigured; hardlink topology could not be verified.".to_owned(),
            fix: Some("Configure download_root and library roots under a shared parent mount such as `/data`.".to_owned()),
            detail: None,
        };
    }
    let dl_dev = device_id(&nearest_existing(Path::new(dl_path)));
    let mut candidate_roots: Vec<String> = Vec::new();
    for r in [&library.movies_root, &library.series_root] {
        let t = r.trim();
        if !t.is_empty() && !candidate_roots.iter().any(|x| x == t) {
            candidate_roots.push(t.to_owned());
        }
    }
    for r in extra_roots {
        let t = r.trim();
        if !t.is_empty() && !candidate_roots.iter().any(|x| x == t) {
            candidate_roots.push(t.to_owned());
        }
    }

    let mut mismatched = Vec::new();
    if let Some(d_dev) = dl_dev {
        for root in &candidate_roots {
            if let Some(r_dev) = device_id(&nearest_existing(Path::new(root))) {
                if r_dev != d_dev {
                    mismatched.push(root.clone());
                }
            }
        }
    }

    if !mismatched.is_empty() {
        let mode_note = if matches!(library.link_kind, LinkKind::Hardlink | LinkKind::Move) {
            "BitTorrent imports and hardlink placements are forced to fall back to full-disk byte copies (2x disk space & slow I/O)."
        } else {
            "Cross-filesystem layout prevents zero-copy hardlinks."
        };
        DoctorCheckDto {
            id: "hardlink-topology".to_owned(),
            section: "Mount Topology".to_owned(),
            title: "Instant Hardlink Volume Topology".to_owned(),
            status: DoctorStatusDto::Warn,
            message: format!(
                "Download root ({dl_path}) sits on a different filesystem mount from library root(s): {}. {mode_note}",
                mismatched.join(", ")
            ),
            fix: Some(
                "Mount one shared parent volume in docker-compose.yml (for example `/mnt/storage:/data`) and place downloads at `/data/downloads` and media at `/data/media/{movies,tv}`.".to_owned(),
            ),
            detail: None,
        }
    } else {
        DoctorCheckDto {
            id: "hardlink-topology".to_owned(),
            section: "Mount Topology".to_owned(),
            title: "Instant Hardlink Volume Topology".to_owned(),
            status: DoctorStatusDto::Ok,
            message: format!(
                "Download root ({dl_path}) shares the same filesystem device (`st_dev`) with configured library roots — instant zero-byte hardlinks active."
            ),
            fix: None,
            detail: None,
        }
    }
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

async fn check_providers(config: &crate::http::state::ConfigServices) -> Vec<DoctorCheckDto> {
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

    let statuses = config.plugins.statuses().await.unwrap_or_default();
    let unhealthy: Vec<(String, String)> = statuses
        .into_iter()
        .filter(|inst| inst.enabled)
        .filter_map(|inst| {
            let check = inst.last?;
            if check.status.healthy {
                None
            } else {
                Some((
                    format!("{} ({})", inst.name, inst.plugin),
                    check.status.message,
                ))
            }
        })
        .collect();
    if !unhealthy.is_empty() {
        let names = unhealthy
            .iter()
            .map(|(id, msg)| format!("{id}: {msg}"))
            .collect::<Vec<_>>()
            .join(" | ");
        out.push(DoctorCheckDto {
            id: "providers-health".to_owned(),
            section: "Integrations".to_owned(),
            title: "Live Plugin Health Monitor".to_owned(),
            status: DoctorStatusDto::Warn,
            message: format!("{} configured integration(s) reported degraded health.", unhealthy.len()),
            fix: Some("Inspect failing credentials or network reachability in Settings -> Accounts / Sources / Integrations.".to_owned()),
            detail: Some(names),
        });
    } else {
        out.push(DoctorCheckDto {
            id: "providers-health".to_owned(),
            section: "Integrations".to_owned(),
            title: "Live Plugin Health Monitor".to_owned(),
            status: DoctorStatusDto::Ok,
            message: "All monitored plugin instances passed their latest health check.".to_owned(),
            fix: None,
            detail: None,
        });
    }
    out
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

#[cfg(unix)]
fn device_id(path: &Path) -> Option<u64> {
    use std::os::unix::fs::MetadataExt;
    std::fs::metadata(path).ok().map(|m| m.dev())
}

#[cfg(not(unix))]
fn device_id(_path: &Path) -> Option<u64> {
    None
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
