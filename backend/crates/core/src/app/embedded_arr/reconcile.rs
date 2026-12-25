//! Non-destructive on-disk path reconciliation for tracked Embedded Lite \*arr files
//! and their sidecar subtitles.
//!
//! When media files (and accompanying sidecars) are consolidated or moved on disk into
//! their canonical `library_movies.folder_path` / `library_series.folder_path`, running
//! a naive disk scan or per-title refresh would delete the missing `library_files` row
//! (cascade-deleting `library_subtitles`) and re-adopt the canonical file with degraded
//! quality/release metadata.
//!
//! [`reconcile_library_paths`], [`reconcile_movie_files`], and [`reconcile_series_files`]
//! heal stale paths in-place via [`EmbeddedCatalogStore::update_file_path`] and
//! [`SubtitleCatalogStore::update_subtitle_path`], preserving `file.id`, quality/cutoff
//! state, `original_release`, `acquisition_id`, `imported_at`, `wanted_jobs`, and
//! subtitle provider/score metadata without deleting unresolved missing rows or renaming
//! consistent folders.

use std::{
    collections::{HashMap, HashSet},
    path::{Component, Path, PathBuf},
};

use crate::{
    app::import::{classify, FileKind},
    domain::CoreError,
    ports::{subtitles::SubtitleCatalogStore, FileOps, LibraryKind},
};

use super::{
    importer::parse_episode_numbers,
    store_port::{CatalogEpisode, CatalogFile, CatalogMovie, CatalogSeries, EmbeddedCatalogStore},
};

/// Summary of a non-destructive path-reconciliation pass.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReconcileReport {
    /// Total tracked `library_files` rows inspected.
    pub files_checked: usize,
    /// Missing `library_files` rows whose `absolute_path` + `relative_path` were healed in-place.
    pub files_reconciled: usize,
    /// Existing `library_files` rows whose `relative_path` was normalized to match `folder_path`.
    pub relative_paths_repaired: usize,
    /// Sidecar `library_subtitles` rows whose `path` was healed in-place.
    pub subtitles_reconciled: usize,
    /// Missing `library_files` rows that could not be unambiguously matched inside `folder_path`.
    pub missing_unresolved: usize,
}

impl ReconcileReport {
    pub fn merge(&mut self, other: Self) {
        self.files_checked += other.files_checked;
        self.files_reconciled += other.files_reconciled;
        self.relative_paths_repaired += other.relative_paths_repaired;
        self.subtitles_reconciled += other.subtitles_reconciled;
        self.missing_unresolved += other.missing_unresolved;
    }
}

/// Collects every currently tracked `library_files.absolute_path` across both movies
/// and series to enforce `UNIQUE(absolute_path)` safety during path reconciliation.
pub async fn collect_occupied_file_paths(
    store: &dyn EmbeddedCatalogStore,
) -> Result<HashSet<String>, CoreError> {
    let mut occupied = HashSet::new();
    for movie in store.list_movies().await? {
        for f in store.list_files_for_movie(movie.id).await? {
            occupied.insert(f.absolute_path);
        }
    }
    for series in store.list_series().await? {
        for f in store.list_files_for_series(series.id).await? {
            occupied.insert(f.absolute_path);
        }
    }
    Ok(occupied)
}

/// Non-destructively reconciles stale `library_files` and sidecar `library_subtitles`
/// paths across all tracked movies and/or series.
///
/// Never deletes un-reconciled missing rows and never renames consistent title folders.
pub async fn reconcile_library_paths(
    store: &dyn EmbeddedCatalogStore,
    subtitle_store: Option<&dyn SubtitleCatalogStore>,
    files: &dyn FileOps,
    filter_kind: Option<LibraryKind>,
) -> Result<ReconcileReport, CoreError> {
    let mut occupied = collect_occupied_file_paths(store).await?;
    let mut report = ReconcileReport::default();

    if matches!(filter_kind, None | Some(LibraryKind::Radarr)) {
        for movie in store.list_movies().await? {
            let sub =
                reconcile_movie_files(store, subtitle_store, files, &movie, &mut occupied).await?;
            report.merge(sub);
        }
    }
    if matches!(filter_kind, None | Some(LibraryKind::Sonarr)) {
        for series in store.list_series().await? {
            let sub =
                reconcile_series_files(store, subtitle_store, files, &series, &mut occupied)
                    .await?;
            report.merge(sub);
        }
    }

    Ok(report)
}

/// Reconciles tracked files (and sidecar subtitles) for one [`CatalogMovie`] inside
/// `movie.folder_path`.
pub async fn reconcile_movie_files(
    store: &dyn EmbeddedCatalogStore,
    subtitle_store: Option<&dyn SubtitleCatalogStore>,
    files: &dyn FileOps,
    movie: &CatalogMovie,
    occupied: &mut HashSet<String>,
) -> Result<ReconcileReport, CoreError> {
    let tracked = store.list_files_for_movie(movie.id).await?;
    if tracked.is_empty() {
        return Ok(ReconcileReport::default());
    }

    let mut report = ReconcileReport::default();
    let mut disk_videos: Option<Vec<DiskVideoEntry>> = None;

    for file in tracked {
        report.files_checked += 1;
        if files.exists(Path::new(&file.absolute_path)).await? {
            if let Some(canon_rel) = canonical_relative_path(&movie.folder_path, &file.absolute_path)
            {
                if canon_rel != file.relative_path {
                    store
                        .update_file_path(file.id, &canon_rel, &file.absolute_path)
                        .await?;
                    report.relative_paths_repaired += 1;
                }
            }
            if let Some(sub_store) = subtitle_store {
                report.subtitles_reconciled += reconcile_subtitles_for_file(
                    sub_store,
                    files,
                    file.id,
                    &file.absolute_path,
                    &file.absolute_path,
                )
                .await?;
            }
            continue;
        }

        let videos = load_folder_videos_once(&mut disk_videos, files, &movie.folder_path).await?;
        let Some((new_abs, new_rel)) =
            find_movie_candidate(&file, &movie.folder_path, videos, occupied)
        else {
            report.missing_unresolved += 1;
            continue;
        };

        if apply_reconciled_file_path(
            store,
            subtitle_store,
            files,
            &file,
            &new_rel,
            &new_abs,
            occupied,
            &mut report,
        )
        .await?
        {
            report.files_reconciled += 1;
        } else {
            report.missing_unresolved += 1;
        }
    }

    Ok(report)
}

/// Reconciles tracked files (and sidecar subtitles) for one [`CatalogSeries`] inside
/// `series.folder_path`.
pub async fn reconcile_series_files(
    store: &dyn EmbeddedCatalogStore,
    subtitle_store: Option<&dyn SubtitleCatalogStore>,
    files: &dyn FileOps,
    series: &CatalogSeries,
    occupied: &mut HashSet<String>,
) -> Result<ReconcileReport, CoreError> {
    let tracked = store.list_files_for_series(series.id).await?;
    if tracked.is_empty() {
        return Ok(ReconcileReport::default());
    }

    let mut report = ReconcileReport::default();
    let mut disk_videos: Option<Vec<DiskVideoEntry>> = None;
    let mut episodes_by_file: Option<HashMap<i64, Vec<(u32, u32)>>> = None;

    for file in tracked {
        report.files_checked += 1;
        if files.exists(Path::new(&file.absolute_path)).await? {
            if let Some(canon_rel) =
                canonical_relative_path(&series.folder_path, &file.absolute_path)
            {
                if canon_rel != file.relative_path {
                    store
                        .update_file_path(file.id, &canon_rel, &file.absolute_path)
                        .await?;
                    report.relative_paths_repaired += 1;
                }
            }
            if let Some(sub_store) = subtitle_store {
                report.subtitles_reconciled += reconcile_subtitles_for_file(
                    sub_store,
                    files,
                    file.id,
                    &file.absolute_path,
                    &file.absolute_path,
                )
                .await?;
            }
            continue;
        }

        let videos = load_folder_videos_once(&mut disk_videos, files, &series.folder_path).await?;
        let ep_map = load_episodes_by_file_once(&mut episodes_by_file, store, series.id).await?;
        let covered = ep_map.get(&file.id).map(Vec::as_slice).unwrap_or(&[]);

        let Some((new_abs, new_rel)) =
            find_series_candidate(&file, &series.folder_path, covered, videos, occupied)
        else {
            report.missing_unresolved += 1;
            continue;
        };

        if apply_reconciled_file_path(
            store,
            subtitle_store,
            files,
            &file,
            &new_rel,
            &new_abs,
            occupied,
            &mut report,
        )
        .await?
        {
            report.files_reconciled += 1;
        } else {
            report.missing_unresolved += 1;
        }
    }

    Ok(report)
}

#[allow(clippy::too_many_arguments)]
async fn apply_reconciled_file_path(
    store: &dyn EmbeddedCatalogStore,
    subtitle_store: Option<&dyn SubtitleCatalogStore>,
    files: &dyn FileOps,
    file: &CatalogFile,
    new_rel: &str,
    new_abs: &str,
    occupied: &mut HashSet<String>,
    report: &mut ReconcileReport,
) -> Result<bool, CoreError> {
    if occupied.contains(new_abs) {
        return Ok(false);
    }
    match store.update_file_path(file.id, new_rel, new_abs).await {
        Ok(Some(_)) => {
            occupied.remove(&file.absolute_path);
            occupied.insert(new_abs.to_owned());
            if let Some(sub_store) = subtitle_store {
                report.subtitles_reconciled += reconcile_subtitles_for_file(
                    sub_store,
                    files,
                    file.id,
                    &file.absolute_path,
                    new_abs,
                )
                .await?;
            }
            Ok(true)
        }
        Ok(None) => Ok(false),
        Err(err) => {
            tracing::warn!(
                file_id = file.id,
                new_path = %new_abs,
                %err,
                "skipping file path reconciliation after store update error"
            );
            Ok(false)
        }
    }
}

struct DiskVideoEntry {
    path: PathBuf,
    abs_str: String,
    rel_str: String,
    file_name: String,
    parent_name: Option<String>,
    size_bytes: i64,
}

async fn load_folder_videos_once<'a>(
    cache: &'a mut Option<Vec<DiskVideoEntry>>,
    files: &dyn FileOps,
    folder_path: &str,
) -> Result<&'a [DiskVideoEntry], CoreError> {
    if cache.is_none() {
        let trimmed = folder_path.trim();
        let mut entries = Vec::new();
        if !trimmed.is_empty() {
            let folder = Path::new(trimmed);
            let mut listed = files.list_files(folder).await?;
            listed.sort_by(|a, b| a.0.cmp(&b.0));
            for (path, size) in listed {
                let abs_str = path.to_string_lossy().into_owned();
                if !matches!(classify(&abs_str), FileKind::Video { .. }) {
                    continue;
                }
                let Some(rel_str) = canonical_relative_path(trimmed, &abs_str) else {
                    continue;
                };
                let Some(file_name) = path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .filter(|s| !s.is_empty())
                else {
                    continue;
                };
                let parent_name = path
                    .parent()
                    .filter(|p| *p != folder)
                    .and_then(|p| p.file_name())
                    .map(|n| n.to_string_lossy().into_owned());
                entries.push(DiskVideoEntry {
                    path,
                    abs_str,
                    rel_str,
                    file_name,
                    parent_name,
                    size_bytes: i64::try_from(size).unwrap_or(i64::MAX),
                });
            }
        }
        *cache = Some(entries);
    }
    Ok(cache.as_deref().unwrap_or(&[]))
}

async fn load_episodes_by_file_once<'a>(
    cache: &'a mut Option<HashMap<i64, Vec<(u32, u32)>>>,
    store: &dyn EmbeddedCatalogStore,
    series_id: i64,
) -> Result<&'a HashMap<i64, Vec<(u32, u32)>>, CoreError> {
    if cache.is_none() {
        let episodes = store.list_episodes(series_id).await?;
        return Ok(cache.insert(group_episodes_by_file(&episodes)));
    }
    match cache.as_ref() {
        Some(map) => Ok(map),
        None => Err(CoreError::permanent("episodes cache missing")),
    }
}

fn group_episodes_by_file(episodes: &[CatalogEpisode]) -> HashMap<i64, Vec<(u32, u32)>> {
    let mut map: HashMap<i64, Vec<(u32, u32)>> = HashMap::new();
    for ep in episodes {
        if let Some(fid) = ep.file_id {
            map.entry(fid)
                .or_default()
                .push((ep.season_number, ep.episode_number));
        }
    }
    for pairs in map.values_mut() {
        pairs.sort_unstable();
        pairs.dedup();
    }
    map
}

fn find_movie_candidate(
    file: &CatalogFile,
    folder_path: &str,
    videos: &[DiskVideoEntry],
    occupied: &HashSet<String>,
) -> Option<(String, String)> {
    let untracked: Vec<&DiskVideoEntry> = videos
        .iter()
        .filter(|v| !occupied.contains(&v.abs_str))
        .collect();
    if untracked.is_empty() {
        return None;
    }

    let old_path = Path::new(&file.absolute_path);
    let old_name = old_path.file_name().map(|n| n.to_string_lossy());

    // Tier 1: exact basename match inside `movie.folder_path`.
    if let Some(name) = old_name.as_deref() {
        let same_name: Vec<&DiskVideoEntry> = untracked
            .iter()
            .copied()
            .filter(|v| v.file_name == name)
            .collect();
        if let Some(picked) = disambiguate_movie_candidates(&same_name, folder_path, file.size_bytes)
        {
            return Some((picked.abs_str.clone(), picked.rel_str.clone()));
        }
    }

    // Tier 2: sole untracked video with exact same `size_bytes` (> 0).
    if file.size_bytes > 0 {
        let same_size: Vec<&DiskVideoEntry> = untracked
            .iter()
            .copied()
            .filter(|v| v.size_bytes == file.size_bytes)
            .collect();
        if same_size.len() == 1 {
            let picked = same_size[0];
            return Some((picked.abs_str.clone(), picked.rel_str.clone()));
        }
    }

    None
}

fn disambiguate_movie_candidates<'a>(
    candidates: &[&'a DiskVideoEntry],
    folder_path: &str,
    expected_size: i64,
) -> Option<&'a DiskVideoEntry> {
    if candidates.is_empty() {
        return None;
    }
    if candidates.len() == 1 {
        return Some(candidates[0]);
    }
    let root = Path::new(folder_path.trim().trim_end_matches('/'));
    let direct: Vec<&DiskVideoEntry> = candidates
        .iter()
        .copied()
        .filter(|c| c.path.parent() == Some(root))
        .collect();
    if direct.len() == 1 {
        return Some(direct[0]);
    }
    if expected_size > 0 {
        let by_size: Vec<&DiskVideoEntry> = candidates
            .iter()
            .copied()
            .filter(|c| c.size_bytes == expected_size)
            .collect();
        if by_size.len() == 1 {
            return Some(by_size[0]);
        }
    }
    None
}

fn find_series_candidate(
    file: &CatalogFile,
    _folder_path: &str,
    covered_episodes: &[(u32, u32)],
    videos: &[DiskVideoEntry],
    occupied: &HashSet<String>,
) -> Option<(String, String)> {
    let untracked: Vec<&DiskVideoEntry> = videos
        .iter()
        .filter(|v| !occupied.contains(&v.abs_str))
        .collect();
    if untracked.is_empty() {
        return None;
    }

    let old_path = Path::new(&file.absolute_path);
    let old_name = old_path.file_name().map(|n| n.to_string_lossy());
    let old_parent = old_path
        .parent()
        .and_then(|p| p.file_name())
        .map(|n| n.to_string_lossy());

    if let Some(name) = old_name.as_deref() {
        // Tier 1: exact `<old_parent_name>/<old_basename>` under `series.folder_path`.
        if let Some(parent) = old_parent.as_deref() {
            let expected_rel = format!("{parent}/{name}");
            let tier1: Vec<&DiskVideoEntry> = untracked
                .iter()
                .copied()
                .filter(|v| v.rel_str == expected_rel)
                .collect();
            if tier1.len() == 1 {
                let picked = tier1[0];
                return Some((picked.abs_str.clone(), picked.rel_str.clone()));
            }
        }

        // Tier 2: exact `<old_basename>` anywhere under `series.folder_path`
        // (preferring matching season folder or exact `size_bytes` when multiple exist).
        let same_name: Vec<&DiskVideoEntry> = untracked
            .iter()
            .copied()
            .filter(|v| v.file_name == name)
            .collect();
        if let Some(picked) =
            disambiguate_series_candidates(&same_name, covered_episodes, file.size_bytes)
        {
            return Some((picked.abs_str.clone(), picked.rel_str.clone()));
        }
    }

    // Tier 3: renamed episode file with exact same `size_bytes` (> 0) AND exact same
    // parsed `(season, episode)` coverage as `library_episodes WHERE file_id = file.id`.
    if file.size_bytes > 0 && !covered_episodes.is_empty() {
        let same_ep_and_size: Vec<&DiskVideoEntry> = untracked
            .iter()
            .copied()
            .filter(|v| v.size_bytes == file.size_bytes)
            .filter(|v| parsed_pairs_match(&v.abs_str, covered_episodes))
            .collect();
        if same_ep_and_size.len() == 1 {
            let picked = same_ep_and_size[0];
            return Some((picked.abs_str.clone(), picked.rel_str.clone()));
        }
    }

    None
}

fn disambiguate_series_candidates<'a>(
    candidates: &[&'a DiskVideoEntry],
    covered_episodes: &[(u32, u32)],
    expected_size: i64,
) -> Option<&'a DiskVideoEntry> {
    if candidates.is_empty() {
        return None;
    }
    if candidates.len() == 1 {
        return Some(candidates[0]);
    }
    if let Some(&(season, _)) = covered_episodes.first() {
        let by_season: Vec<&DiskVideoEntry> = candidates
            .iter()
            .copied()
            .filter(|c| {
                c.parent_name
                    .as_deref()
                    .is_some_and(|dir| season_dir_matches(dir, season))
            })
            .collect();
        if by_season.len() == 1 {
            return Some(by_season[0]);
        }
    }
    if expected_size > 0 {
        let by_size: Vec<&DiskVideoEntry> = candidates
            .iter()
            .copied()
            .filter(|c| c.size_bytes == expected_size)
            .collect();
        if by_size.len() == 1 {
            return Some(by_size[0]);
        }
    }
    None
}

fn season_dir_matches(dir_name: &str, season: u32) -> bool {
    let lower = dir_name.trim().to_ascii_lowercase();
    if season == 0 && lower == "specials" {
        return true;
    }
    lower == format!("season {season}")
        || lower == format!("season {season:02}")
        || lower == format!("s{season:02}")
}

fn parsed_pairs_match(video_path: &str, expected: &[(u32, u32)]) -> bool {
    let Some((season, eps)) = parse_episode_numbers(video_path, None) else {
        return false;
    };
    let mut parsed: Vec<(u32, u32)> = eps.into_iter().map(|e| (season, e)).collect();
    parsed.sort_unstable();
    parsed.dedup();
    parsed == expected
}

async fn reconcile_subtitles_for_file(
    subtitle_store: &dyn SubtitleCatalogStore,
    files: &dyn FileOps,
    file_id: i64,
    old_video_abs: &str,
    new_video_abs: &str,
) -> Result<usize, CoreError> {
    let subs = subtitle_store.list_subtitles_for_file(file_id).await?;
    if subs.is_empty() {
        return Ok(0);
    }

    let Some(new_video_dir) = Path::new(new_video_abs).parent() else {
        return Ok(0);
    };
    let old_stem = Path::new(old_video_abs)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned());
    let new_stem = Path::new(new_video_abs)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned());

    let mut reconciled = 0usize;
    for sub in subs {
        let Some(old_sub_path) = sub.path.as_deref().map(str::trim).filter(|p| !p.is_empty())
        else {
            // Embedded subtitle (`path = None`) — never touch.
            continue;
        };
        if files.exists(Path::new(old_sub_path)).await? {
            continue;
        }
        let Some(old_sub_name) = Path::new(old_sub_path)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .filter(|s| !s.is_empty())
        else {
            continue;
        };

        let mut candidates = Vec::with_capacity(4);
        candidates.push(new_video_dir.join(&old_sub_name));
        if let (Some(old_s), Some(new_s)) = (old_stem.as_deref(), new_stem.as_deref()) {
            if old_s != new_s {
                if let Some(suffix) = strip_stem_dot(&old_sub_name, old_s) {
                    candidates.push(new_video_dir.join(format!("{new_s}.{suffix}")));
                }
            }
        }
        candidates.push(new_video_dir.join("Subs").join(&old_sub_name));
        candidates.push(new_video_dir.join("Subtitles").join(&old_sub_name));

        for cand in candidates {
            if files.exists(&cand).await? {
                let cand_str = normalize_path_slashes(&cand);
                if subtitle_store.update_subtitle_path(sub.id, &cand_str).await? {
                    reconciled += 1;
                }
                break;
            }
        }
    }

    Ok(reconciled)
}

fn strip_stem_dot<'a>(file_name: &'a str, stem: &str) -> Option<&'a str> {
    file_name
        .strip_prefix(stem)
        .and_then(|rest| rest.strip_prefix('.'))
        .filter(|suffix| !suffix.is_empty())
}

/// Computes the normalized forward-slash relative path of `abs_path` under `folder_path`.
pub fn canonical_relative_path(folder_path: &str, abs_path: &str) -> Option<String> {
    let trimmed = folder_path.trim();
    if trimmed.is_empty() {
        return None;
    }
    let clean_folder = trimmed.trim_end_matches('/');
    let base = if clean_folder.is_empty() {
        Path::new("/")
    } else {
        Path::new(clean_folder)
    };
    let rel = Path::new(abs_path).strip_prefix(base).ok()?;
    let parts: Vec<String> = rel
        .components()
        .filter_map(|c| match c {
            Component::Normal(s) => Some(s.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect();
    if parts.is_empty() {
        None
    } else {
        Some(parts.join("/"))
    }
}

fn normalize_path_slashes(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use std::sync::Arc;

    use crate::{
        app::embedded_arr::store_port::{
            CatalogMediaKind, CatalogSeason, FakeEmbeddedCatalogStore,
        },
        ports::subtitles::{CatalogSubtitleRecord, InMemorySubtitleCatalogStore},
        testing::FakeFileOps,
    };

    use super::*;

    fn seed_series_file(
        rel: &str,
        abs: &str,
        size: i64,
        quality: &str,
        score: i32,
        orig: &str,
        acq: &str,
    ) -> CatalogFile {
        CatalogFile {
            kind: CatalogMediaKind::Episode,
            relative_path: rel.to_owned(),
            absolute_path: abs.to_owned(),
            size_bytes: size,
            quality_name: quality.to_owned(),
            quality_score: score,
            original_release: Some(orig.to_owned()),
            acquisition_id: Some(acq.to_owned()),
            placed_kind: "hardlink".to_owned(),
            probed_json: r#"{"container":"mkv"}"#.to_owned(),
            ..CatalogFile::default()
        }
    }

    #[tokio::test]
    async fn reconciles_consolidated_series_and_sidecar_subtitles_preserving_metadata() {
        let store = Arc::new(FakeEmbeddedCatalogStore::with_seeded_defaults());
        let subs = Arc::new(InMemorySubtitleCatalogStore::new());
        let files = Arc::new(FakeFileOps::new());

        let rf = store
            .add_root_folder(LibraryKind::Sonarr, "/data/media/tv", 1_000)
            .await
            .unwrap();
        let series = store
            .insert_series(
                &CatalogSeries {
                    tvdb_id: 270915,
                    tmdb_id: Some(60574),
                    title: "Peaky Blinders".to_owned(),
                    title_folded: "peaky blinders".to_owned(),
                    year: Some(2013),
                    root_folder_id: rf.id,
                    folder_path: "/data/media/tv/Peaky Blinders".to_owned(),
                    season_folder: true,
                    quality_profile_id: 1,
                    monitored: true,
                    ..CatalogSeries::default()
                },
                &[CatalogSeason {
                    series_id: 0,
                    season_number: 6,
                    monitored: true,
                    ..CatalogSeason::default()
                }],
                &[CatalogEpisode {
                    season_number: 6,
                    episode_number: 1,
                    title: "Black Day".to_owned(),
                    monitored: true,
                    ..CatalogEpisode::default()
                }],
                1_000,
            )
            .await
            .unwrap();

        let old_abs = "/data/media/tv/Peaky Blinders (2013)/Season 6/Peaky Blinders (2013) - S06E01.mkv";
        let old_sub = "/data/media/tv/Peaky Blinders (2013)/Season 6/Peaky Blinders (2013) - S06E01.vi.ass";
        let new_abs = "/data/media/tv/Peaky Blinders/Season 6/Peaky Blinders (2013) - S06E01.mkv";
        let new_sub = "/data/media/tv/Peaky Blinders/Season 6/Peaky Blinders (2013) - S06E01.vi.ass";

        let file_rec = seed_series_file(
            "Peaky Blinders (2013) - S06E01.mkv",
            old_abs,
            2_500_000_000,
            "bluray-1080p",
            130,
            "Peaky.Blinders.S06.1080p.BluRay.x264-CARVED",
            "acq-carved-1",
        );
        let registered = store
            .register_episode_file(series.id, &[(6, 1)], &file_rec, true, 5_000)
            .await
            .unwrap()
            .stored;

        let sub_row = subs
            .upsert_subtitle(
                &CatalogSubtitleRecord {
                    id: 0,
                    file_id: registered.id,
                    language: "vi".to_owned(),
                    format: "ass".to_owned(),
                    path: Some(old_sub.to_owned()),
                    provider: Some("subdl".to_owned()),
                    score: 118,
                    hearing_impaired: false,
                    forced: false,
                    created_at: 5_500,
                },
                5_500,
            )
            .await
            .unwrap();
        let emb_row = subs
            .upsert_subtitle(
                &CatalogSubtitleRecord {
                    id: 0,
                    file_id: registered.id,
                    language: "en".to_owned(),
                    format: "embedded".to_owned(),
                    path: None,
                    provider: Some("probe".to_owned()),
                    score: 100,
                    hearing_impaired: false,
                    forced: false,
                    created_at: 5_500,
                },
                5_500,
            )
            .await
            .unwrap();

        // Simulate disk consolidation into canonical folder.
        files.add_file(new_abs, 2_500_000_000);
        files.add_file(new_sub, 42_000);

        let report = reconcile_library_paths(
            store.as_ref(),
            Some(subs.as_ref()),
            files.as_ref(),
            Some(LibraryKind::Sonarr),
        )
        .await
        .unwrap();
        assert_eq!(report.files_checked, 1);
        assert_eq!(report.files_reconciled, 1);
        assert_eq!(report.subtitles_reconciled, 1);
        assert_eq!(report.missing_unresolved, 0);

        let healed = store.get_file(registered.id).await.unwrap().unwrap();
        assert_eq!(healed.id, registered.id);
        assert_eq!(healed.absolute_path, new_abs);
        assert_eq!(
            healed.relative_path,
            "Season 6/Peaky Blinders (2013) - S06E01.mkv"
        );
        assert_eq!(healed.quality_name, "bluray-1080p");
        assert_eq!(healed.quality_score, 130);
        assert_eq!(
            healed.original_release.as_deref(),
            Some("Peaky.Blinders.S06.1080p.BluRay.x264-CARVED")
        );
        assert_eq!(healed.acquisition_id.as_deref(), Some("acq-carved-1"));
        assert_eq!(healed.imported_at, 5_000);

        let eps = store.list_episodes(series.id).await.unwrap();
        assert_eq!(eps[0].file_id, Some(registered.id));
        assert!(eps[0].has_file);
        assert!(eps[0].cutoff_met);
        assert!(store.list_wanted_jobs(None).await.unwrap().is_empty());

        let updated_subs = subs.list_subtitles_for_file(registered.id).await.unwrap();
        let sidecar = updated_subs.iter().find(|s| s.id == sub_row.id).unwrap();
        assert_eq!(sidecar.path.as_deref(), Some(new_sub));
        assert_eq!(sidecar.provider.as_deref(), Some("subdl"));
        assert_eq!(sidecar.score, 118);
        let emb = updated_subs.iter().find(|s| s.id == emb_row.id).unwrap();
        assert_eq!(emb.path, None);
    }

    #[tokio::test]
    async fn reconciles_consolidated_movie_preserving_metadata() {
        let store = Arc::new(FakeEmbeddedCatalogStore::with_seeded_defaults());
        let files = Arc::new(FakeFileOps::new());

        let rf = store
            .add_root_folder(LibraryKind::Radarr, "/data/media/movies", 1_000)
            .await
            .unwrap();
        let movie = store
            .save_movie(
                &CatalogMovie {
                    tmdb_id: 682153,
                    title: "Doraemon: Nobita's New Dinosaur".to_owned(),
                    title_folded: "doraemon nobitas new dinosaur".to_owned(),
                    year: Some(2020),
                    root_folder_id: rf.id,
                    folder_path: "/data/media/movies/Doraemon - Nobita's New Dinosaur (2020)"
                        .to_owned(),
                    quality_profile_id: 1,
                    monitored: true,
                    ..CatalogMovie::default()
                },
                1_000,
            )
            .await
            .unwrap();

        let old_abs = "/data/media/movies/Doraemon_ Nobita's New Dinosaur (2020)/Doraemon_ Nobita's New Dinosaur (2020).mp4";
        let new_abs = "/data/media/movies/Doraemon - Nobita's New Dinosaur (2020)/Doraemon_ Nobita's New Dinosaur (2020).mp4";

        let registered = store
            .register_movie_file(
                movie.id,
                &CatalogFile {
                    kind: CatalogMediaKind::Movie,
                    relative_path: "Doraemon_ Nobita's New Dinosaur (2020).mp4".to_owned(),
                    absolute_path: old_abs.to_owned(),
                    size_bytes: 1_900_000_000,
                    quality_name: "bluray-1080p".to_owned(),
                    quality_score: 130,
                    release_group: Some("YTS.MX".to_owned()),
                    original_release: Some(
                        "Doraemon.The.Movie.Nobitas.New.Dinosaur.2020.1080p.BluRay.x264-[YTS.MX].mp4"
                            .to_owned(),
                    ),
                    acquisition_id: Some("acq-doraemon-22".to_owned()),
                    ..CatalogFile::default()
                },
                true,
                7_000,
            )
            .await
            .unwrap()
            .stored;

        files.add_file(new_abs, 1_900_000_000);

        let report =
            reconcile_library_paths(store.as_ref(), None, files.as_ref(), Some(LibraryKind::Radarr))
                .await
                .unwrap();
        assert_eq!(report.files_reconciled, 1);
        assert_eq!(report.missing_unresolved, 0);

        let healed = store.get_file(registered.id).await.unwrap().unwrap();
        assert_eq!(healed.id, registered.id);
        assert_eq!(healed.absolute_path, new_abs);
        assert_eq!(
            healed.relative_path,
            "Doraemon_ Nobita's New Dinosaur (2020).mp4"
        );
        assert_eq!(healed.quality_name, "bluray-1080p");
        assert_eq!(healed.release_group.as_deref(), Some("YTS.MX"));
        assert_eq!(healed.acquisition_id.as_deref(), Some("acq-doraemon-22"));
        assert_eq!(healed.imported_at, 7_000);
    }

    #[tokio::test]
    async fn collision_guard_skips_target_already_tracked_by_another_row() {
        let store = Arc::new(FakeEmbeddedCatalogStore::with_seeded_defaults());
        let files = Arc::new(FakeFileOps::new());

        let rf = store
            .add_root_folder(LibraryKind::Sonarr, "/data/media/tv", 1_000)
            .await
            .unwrap();
        let series = store
            .insert_series(
                &CatalogSeries {
                    tvdb_id: 1001,
                    title: "Show".to_owned(),
                    title_folded: "show".to_owned(),
                    root_folder_id: rf.id,
                    folder_path: "/data/media/tv/Show".to_owned(),
                    quality_profile_id: 1,
                    monitored: true,
                    ..CatalogSeries::default()
                },
                &[],
                &[
                    CatalogEpisode {
                        season_number: 1,
                        episode_number: 1,
                        title: "Ep 1".to_owned(),
                        monitored: true,
                        ..CatalogEpisode::default()
                    },
                    CatalogEpisode {
                        season_number: 1,
                        episode_number: 2,
                        title: "Ep 2".to_owned(),
                        monitored: true,
                        ..CatalogEpisode::default()
                    },
                ],
                1_000,
            )
            .await
            .unwrap();

        let canonical = "/data/media/tv/Show/Season 1/Show - S01E01.mkv";
        let stale = "/data/media/tv/Show (2020)/Season 1/Show - S01E01.mkv";

        let live = store
            .register_episode_file(
                series.id,
                &[(1, 1)],
                &seed_series_file(
                    "Season 1/Show - S01E01.mkv",
                    canonical,
                    1_000,
                    "WEB-DL-1080p",
                    120,
                    "Show.S01E01.1080p",
                    "acq-live",
                ),
                true,
                1_000,
            )
            .await
            .unwrap()
            .stored;
        let orphan = store
            .register_episode_file(
                series.id,
                &[(1, 2)],
                &seed_series_file(
                    "Show - S01E01.mkv",
                    stale,
                    1_000,
                    "WEB-DL-720p",
                    100,
                    "Show.S01E01.720p",
                    "acq-stale",
                ),
                true,
                1_000,
            )
            .await
            .unwrap()
            .stored;

        files.add_file(canonical, 1_000);

        let report =
            reconcile_library_paths(store.as_ref(), None, files.as_ref(), Some(LibraryKind::Sonarr))
                .await
                .unwrap();
        assert_eq!(report.files_reconciled, 0);
        assert_eq!(report.missing_unresolved, 1);

        // Live row untouched; orphan row did NOT overwrite canonical path and was NOT deleted.
        assert_eq!(
            store.get_file(live.id).await.unwrap().unwrap().absolute_path,
            canonical
        );
        assert_eq!(
            store
                .get_file(orphan.id)
                .await
                .unwrap()
                .unwrap()
                .absolute_path,
            stale
        );
    }

    #[tokio::test]
    async fn leaves_truly_missing_files_and_consistent_bluey_folder_untouched() {
        let store = Arc::new(FakeEmbeddedCatalogStore::with_seeded_defaults());
        let files = Arc::new(FakeFileOps::new());

        let rf = store
            .add_root_folder(LibraryKind::Sonarr, "/data/media/tv", 1_000)
            .await
            .unwrap();
        let bluey = store
            .insert_series(
                &CatalogSeries {
                    tvdb_id: 353546,
                    tmdb_id: Some(82728),
                    title: "Bluey (2018)".to_owned(),
                    title_folded: "bluey 2018".to_owned(),
                    year: Some(2018),
                    root_folder_id: rf.id,
                    folder_path: "/data/media/tv/Bluey (2018) (2018)".to_owned(),
                    quality_profile_id: 1,
                    monitored: false,
                    ..CatalogSeries::default()
                },
                &[],
                &[
                    CatalogEpisode {
                        season_number: 1,
                        episode_number: 1,
                        title: "Magic Xylophone".to_owned(),
                        monitored: false,
                        ..CatalogEpisode::default()
                    },
                    CatalogEpisode {
                        season_number: 1,
                        episode_number: 2,
                        title: "Hospital".to_owned(),
                        monitored: false,
                        ..CatalogEpisode::default()
                    },
                ],
                1_000,
            )
            .await
            .unwrap();

        let bluey_ep1 = "/data/media/tv/Bluey (2018) (2018)/Season 1/Bluey (2018) (2018) - S01E01.mkv";
        let gone_ep2 = "/data/media/tv/Bluey (2018) (2018)/Season 1/Bluey (2018) (2018) - S01E02.mkv";
        let f1 = store
            .register_episode_file(
                bluey.id,
                &[(1, 1)],
                &seed_series_file(
                    "Season 1/Bluey (2018) (2018) - S01E01.mkv",
                    bluey_ep1,
                    500_000,
                    "Unknown-1080p",
                    120,
                    "Bluey.S01E01",
                    "acq-b1",
                ),
                true,
                1_000,
            )
            .await
            .unwrap()
            .stored;
        let f2 = store
            .register_episode_file(
                bluey.id,
                &[(1, 2)],
                &seed_series_file(
                    "Season 1/Bluey (2018) (2018) - S01E02.mkv",
                    gone_ep2,
                    500_000,
                    "Unknown-1080p",
                    120,
                    "Bluey.S01E02",
                    "acq-b2",
                ),
                true,
                1_000,
            )
            .await
            .unwrap()
            .stored;

        // Only ep1 exists on disk; ep2 is genuinely missing.
        files.add_file(bluey_ep1, 500_000);

        let report =
            reconcile_library_paths(store.as_ref(), None, files.as_ref(), Some(LibraryKind::Sonarr))
                .await
                .unwrap();
        assert_eq!(report.files_checked, 2);
        assert_eq!(report.files_reconciled, 0);
        assert_eq!(report.relative_paths_repaired, 0);
        assert_eq!(report.missing_unresolved, 1);

        // Bluey folder and both DB rows remain intact (non-destructive).
        assert_eq!(
            store.get_series(bluey.id).await.unwrap().unwrap().folder_path,
            "/data/media/tv/Bluey (2018) (2018)"
        );
        assert_eq!(
            store.get_file(f1.id).await.unwrap().unwrap().absolute_path,
            bluey_ep1
        );
        assert_eq!(
            store.get_file(f2.id).await.unwrap().unwrap().absolute_path,
            gone_ep2
        );
    }
}
