//! Shared pure & persistence helpers for 1-click `*arr` migration and
//! existing-disk library scanning.

use std::{
    collections::HashMap,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

use flasharr_core::{
    app::embedded_arr::{CatalogFile, CatalogQualityProfile, EmbeddedCatalogStore},
    domain::{
        media::MediaKind,
        media_probe::{self, ContainerFormat, MediaProbeReport, ProbeError},
        CoreError, Timestamp,
    },
};
use flasharr_store::{
    embedded_library::{
        CatalogMediaKind as StoreMediaKind, MovieStatus, RootFolderRecord, SeriesStatus, SeriesType,
    },
    SqliteEmbeddedLibraryRepo,
};

use crate::http::dto::library_migrate::UnmatchedDiskFileDto;
use flasharr_core::app::embedded_arr::scanner::{UnmatchedDiskFile, UnmatchedReason};

pub(super) fn probe_local_file_if_present(
    record: &mut CatalogFile,
    path: &Path,
) -> Result<(), ProbeError> {
    media_probe::safety::check_path_safety(path)?;
    if !path.exists() {
        return Ok(());
    }
    let report = media_probe::probe_path(path)?;
    if let Ok(meta) = std::fs::metadata(path) {
        if record.size_bytes <= 0 {
            record.size_bytes = i64::try_from(meta.len()).unwrap_or(i64::MAX);
        }
    }
    if report.container != ContainerFormat::Unknown {
        apply_probe_report(record, &report);
    }
    Ok(())
}

fn apply_probe_report(record: &mut CatalogFile, report: &MediaProbeReport) {
    if let Ok(json) = serde_json::to_string(report) {
        record.probed_json = json;
    }
    if record.resolution.is_none() {
        record.resolution = report.primary_resolution_label().map(str::to_owned);
    }
    if let Some(v) = report.video_tracks.first() {
        if record.video_codec.is_none() && !v.codec.is_empty() {
            record.video_codec = Some(v.codec.clone());
        }
        if let Some(hdr) = v.hdr_hint.as_deref() {
            let tag = if hdr.eq_ignore_ascii_case("DolbyVision") {
                "DV"
            } else {
                "HDR"
            };
            if !record.hdr_flags.iter().any(|f| f == tag) {
                record.hdr_flags.push(tag.to_owned());
            }
        }
    }
    if record.audio_codec.is_none() {
        if let Some(a) = report.audio_tracks.first() {
            if !a.codec.is_empty() {
                record.audio_codec = Some(a.codec.clone());
            }
        }
    }
    for (present, tag) in [
        (report.has_audio_lang("vi"), "vi-dub"),
        (report.has_embedded_subtitle_lang("vi"), "vi-sub"),
        (report.has_embedded_subtitle_lang("en"), "en-sub"),
    ] {
        if present && !record.languages.iter().any(|l| l == tag) {
            record.languages.push(tag.to_owned());
        }
    }
}

pub(super) async fn load_root_folder_map(
    repo: &SqliteEmbeddedLibraryRepo,
) -> Result<HashMap<String, RootFolderRecord>, CoreError> {
    let list = repo.list_root_folders(None).await?;
    Ok(list
        .into_iter()
        .map(|r| (normalize_dir_path(&r.path), r))
        .collect())
}

pub(super) async fn ensure_root_folder(
    repo: &SqliteEmbeddedLibraryRepo,
    kind: StoreMediaKind,
    raw_path: &str,
    roots: &mut HashMap<String, RootFolderRecord>,
    imported_counter: Option<&mut usize>,
) -> Result<(i64, String), CoreError> {
    let clean = normalize_dir_path(raw_path);
    if let Some(existing) = roots.get(&clean) {
        return Ok((existing.id, existing.path.clone()));
    }
    let added = repo.add_root_folder(kind, &clean).await?;
    if let Some(counter) = imported_counter {
        *counter += 1;
    }
    let out = (added.id, added.path.clone());
    roots.insert(clean, added);
    Ok(out)
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn resolve_title_paths(
    repo: &SqliteEmbeddedLibraryRepo,
    kind: StoreMediaKind,
    root_folder_path: Option<&str>,
    item_path: Option<&str>,
    title: &str,
    year: Option<u16>,
    roots: &mut HashMap<String, RootFolderRecord>,
    imported_counter: &mut usize,
) -> Result<(i64, String), CoreError> {
    let inferred_root = root_folder_path
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .or_else(|| {
            item_path
                .and_then(|p| Path::new(p).parent())
                .map(|p| p.to_string_lossy().into_owned())
                .filter(|s| !s.trim().is_empty())
        })
        .or_else(|| {
            roots
                .values()
                .find(|r| r.kind == kind)
                .map(|r| r.path.clone())
        })
        .unwrap_or_else(|| match kind {
            StoreMediaKind::Movie => "/movies".to_owned(),
            StoreMediaKind::Series => "/tv".to_owned(),
        });
    let (root_id, root_clean) =
        ensure_root_folder(repo, kind, &inferred_root, roots, Some(imported_counter)).await?;
    let folder = match item_path.map(str::trim).filter(|s| !s.is_empty()) {
        Some(p) => normalize_dir_path(p),
        None => {
            let safe_title = title.replace('/', "-");
            match year {
                Some(y) => format!("{root_clean}/{safe_title} ({y})"),
                None => format!("{root_clean}/{safe_title}"),
            }
        }
    };
    Ok((root_id, folder))
}

pub(super) fn find_enclosing_root<'a>(
    path: &str,
    roots: &'a HashMap<String, RootFolderRecord>,
) -> Option<&'a RootFolderRecord> {
    roots
        .values()
        .filter(|r| {
            let prefix = normalize_dir_path(&r.path);
            path == prefix
                || path
                    .strip_prefix(&prefix)
                    .is_some_and(|rest| rest.starts_with('/'))
        })
        .max_by_key(|r| r.path.len())
}

pub(super) async fn ensure_non_empty_tag(
    repo: &SqliteEmbeddedLibraryRepo,
    label: &str,
    now_ms: i64,
) -> Result<(), CoreError> {
    let trimmed = label.trim();
    if !trimmed.is_empty() {
        EmbeddedCatalogStore::ensure_tag(repo, trimmed, now_ms).await?;
    }
    Ok(())
}

pub(super) fn load_default_catalog_profile(
    profiles: &[CatalogQualityProfile],
) -> CatalogQualityProfile {
    profiles
        .iter()
        .find(|p| p.is_default)
        .or_else(|| profiles.first())
        .cloned()
        .unwrap_or_else(|| CatalogQualityProfile {
            id: 1,
            kind: None,
            name: "Standard 1080p".to_owned(),
            cutoff_quality: "BluRay-1080p".to_owned(),
            upgrade_allowed: true,
            items: vec!["WEB-DL-1080p".to_owned(), "BluRay-1080p".to_owned()],
            rules_json: "{}".to_owned(),
            is_default: true,
            created_at: 0,
            updated_at: 0,
        })
}

pub(super) fn unmatched_to_dto(item: UnmatchedDiskFile) -> UnmatchedDiskFileDto {
    let kind = match item.media_kind {
        MediaKind::Movie => "movie",
        MediaKind::Series => "series",
    };
    let reason = match item.reason {
        UnmatchedReason::UnparseableTitle => "unparseable_title".to_owned(),
        UnmatchedReason::MissingEpisodeNumber => "missing_episode_number".to_owned(),
        UnmatchedReason::MetadataNotFound => "metadata_not_found".to_owned(),
        UnmatchedReason::ProviderError(msg) => format!("provider_error: {msg}"),
    };
    UnmatchedDiskFileDto {
        path: item.path.to_string_lossy().into_owned(),
        kind: kind.to_owned(),
        parsed_title: item.parsed_title,
        parsed_year: item.parsed_year,
        reason,
    }
}

pub(super) fn parse_radarr_movie_status(raw: Option<&str>) -> MovieStatus {
    match raw
        .map(str::trim)
        .unwrap_or("released")
        .to_ascii_lowercase()
        .as_str()
    {
        "announced" | "tba" => MovieStatus::Announced,
        "incinemas" | "in_cinemas" => MovieStatus::InCinemas,
        _ => MovieStatus::Released,
    }
}

pub(super) fn parse_sonarr_series_type(raw: Option<&str>) -> SeriesType {
    match raw
        .map(str::trim)
        .unwrap_or("standard")
        .to_ascii_lowercase()
        .as_str()
    {
        "daily" => SeriesType::Daily,
        "anime" => SeriesType::Anime,
        _ => SeriesType::Standard,
    }
}

pub(super) fn parse_sonarr_series_status(raw: Option<&str>) -> SeriesStatus {
    match raw
        .map(str::trim)
        .unwrap_or("continuing")
        .to_ascii_lowercase()
        .as_str()
    {
        "ended" => SeriesStatus::Ended,
        "upcoming" => SeriesStatus::Upcoming,
        _ => SeriesStatus::Continuing,
    }
}

pub(super) fn normalize_dir_path(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed == "/" {
        return "/".to_owned();
    }
    let stripped = trimmed.trim_end_matches('/');
    if stripped.is_empty() && trimmed.starts_with('/') {
        "/".to_owned()
    } else {
        stripped.to_owned()
    }
}

pub(super) fn now_epoch_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

pub(super) fn synthetic_external_id(
    ns: &str,
    title: &str,
    year: Option<u16>,
    extra: Option<&str>,
) -> u32 {
    let mut hash: u32 = 0x811C_9DC5;
    for byte in ns
        .bytes()
        .chain(*b":")
        .chain(title.trim().to_ascii_lowercase().bytes())
        .chain(*b":")
        .chain(year.unwrap_or(0).to_le_bytes())
        .chain(*b":")
        .chain(extra.unwrap_or("").bytes())
    {
        hash ^= u32::from(byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    1_900_000_000 + (hash % 200_000_000)
}

pub(super) fn parse_iso_date_ms(raw: &str) -> Option<Timestamp> {
    let s = raw.trim();
    if s.len() < 10 {
        return None;
    }
    let year: i64 = s.get(0..4)?.parse().ok()?;
    if s.as_bytes().get(4) != Some(&b'-') || s.as_bytes().get(7) != Some(&b'-') {
        return None;
    }
    let month: i64 = s.get(5..7)?.parse().ok()?;
    let day: i64 = s.get(8..10)?.parse().ok()?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let (hh, mm, ss) = parse_optional_hms(s.get(10..).unwrap_or(""));
    let days = civil_days_from_epoch(year, month, day);
    let secs = days
        .saturating_mul(86_400)
        .saturating_add(hh * 3_600 + mm * 60 + ss);
    Some(Timestamp(secs.saturating_mul(1_000)))
}

fn parse_optional_hms(rest: &str) -> (i64, i64, i64) {
    let trimmed = rest.trim_start_matches(['T', 't', ' ']);
    if trimmed.len() < 8 {
        return (0, 0, 0);
    }
    let hh = trimmed.get(0..2).and_then(|v| v.parse().ok()).unwrap_or(0);
    let mm = trimmed.get(3..5).and_then(|v| v.parse().ok()).unwrap_or(0);
    let ss = trimmed.get(6..8).and_then(|v| v.parse().ok()).unwrap_or(0);
    (hh, mm, ss)
}

fn civil_days_from_epoch(year: i64, month: i64, day: i64) -> i64 {
    let y = year - i64::from(month <= 2);
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let doy = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}
