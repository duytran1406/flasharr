//! Existing-disk `/movies` & `/tv` library folder scanner and adoption engine (KR2.4).
//!
//! [`LibraryDiskScanner`] walks configured movie and TV root folders through
//! [`FileOps`], filters temporary/extra/non-video artifacts, pairs video files
//! with sidecar subtitles (`<stem>.vi.srt`, `<stem>.vie.srt`, `<stem>.en.srt`,
//! `<stem>.eng.ass`, etc.), extracts clean titles, years, external ID folder
//! tags (`{tmdb-12345}`, `[tmdbid-12345]`, `{tvdb-67890}`), multi-episode numbers
//! (`S01E01E02`, `S01E02-E03`), and quality/custom-format attributes via
//! `smart_parse`, and resolves canonical metadata via [`MetadataProvider`] with
//! per-folder caching and idempotent path deduplication.

mod filter;
mod parse;
mod resolve;

#[cfg(test)]
mod tests;

use std::{
    collections::{BTreeMap, HashSet},
    path::{Path, PathBuf},
    sync::Arc,
};

use serde::{Deserialize, Serialize};

use crate::{
    domain::{
        media::{ExternalIds, MediaKind},
        release::quality::QualityAttributes,
        CoreError,
    },
    ports::{FileOps, MediaDetails, MetadataProvider, SeasonInfo},
};

use self::{
    filter::{build_tracked_lookup, match_sidecar_subtitles, partition_root_files},
    parse::{parse_movie_entry, parse_series_entry},
    resolve::{FolderMetadataResolver, MetadataCacheKey, ResolveTarget},
};

/// One detected sidecar subtitle file paired with a scanned video file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SidecarSubtitle {
    /// Full path to the sidecar subtitle file on disk.
    pub path: PathBuf,
    /// Normalized language code (`"vi"`, `"en"`, `"ja"`, etc., or `"und"` if untagged).
    pub language: String,
    /// Lowercase subtitle container format (`"srt"`, `"ass"`, `"ssa"`, `"vtt"`, `"sub"`, `"smi"`).
    pub format: String,
    /// True when `.forced.` / `.foreign.` is tagged in the sidecar suffix.
    pub forced: bool,
    /// True when `.sdh.` / `.hi.` / `.cc.` is tagged in the sidecar suffix.
    pub hearing_impaired: bool,
}

/// One adopted movie file and its resolved canonical metadata.
#[derive(Debug, Clone, PartialEq)]
pub struct ScannedMovie {
    pub metadata: MediaDetails,
    pub folder_path: PathBuf,
    pub file_path: PathBuf,
    pub size_bytes: u64,
    pub quality: QualityAttributes,
    pub sidecar_subtitles: Vec<SidecarSubtitle>,
}

/// One mapped episode on disk within a [`ScannedSeason`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScannedEpisode {
    pub season_number: u32,
    pub episode_number: u32,
    /// All episode numbers covered by `file_path` (e.g. `[2, 3]` for `S01E02-E03.mkv`).
    pub covered_episodes: Vec<u32>,
    pub file_path: PathBuf,
    pub size_bytes: u64,
    pub quality: QualityAttributes,
    pub sidecar_subtitles: Vec<SidecarSubtitle>,
}

/// One season discovered on disk for a [`ScannedSeries`].
#[derive(Debug, Clone, PartialEq)]
pub struct ScannedSeason {
    pub season_number: u32,
    pub season_info: Option<SeasonInfo>,
    pub episodes: Vec<ScannedEpisode>,
}

/// One adopted TV series with its discovered seasons and mapped episode files.
#[derive(Debug, Clone, PartialEq)]
pub struct ScannedSeries {
    pub metadata: MediaDetails,
    pub folder_path: PathBuf,
    pub seasons: Vec<ScannedSeason>,
}

/// Why a candidate video file on disk could not be adopted automatically.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UnmatchedReason {
    /// Neither folder name nor filename yielded a usable title.
    UnparseableTitle,
    /// Video file under `series_root` had no recognizable season/episode number.
    MissingEpisodeNumber,
    /// No configured metadata provider matched the parsed title/year or tagged ID.
    MetadataNotFound,
    /// Metadata provider returned an unexpected error.
    ProviderError(String),
}

/// A video file on disk that could not be matched to canonical metadata or episode numbers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnmatchedDiskFile {
    pub path: PathBuf,
    pub media_kind: MediaKind,
    pub parsed_title: Option<String>,
    pub parsed_year: Option<u16>,
    pub external_ids: ExternalIds,
    pub reason: UnmatchedReason,
}

/// Complete deterministic report from scanning movie and TV library roots.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DiskScanReport {
    pub adopted_movies: Vec<ScannedMovie>,
    pub adopted_series: Vec<ScannedSeries>,
    pub unmatched_files: Vec<UnmatchedDiskFile>,
    /// Number of candidate video files skipped because they were already tracked.
    pub skipped_tracked: usize,
}

impl DiskScanReport {
    /// Returns every newly adopted movie and episode file path as a deduplication set.
    pub fn adopted_file_paths(&self) -> HashSet<String> {
        let mut paths = HashSet::new();
        for movie in &self.adopted_movies {
            paths.insert(movie.file_path.to_string_lossy().into_owned());
        }
        for series in &self.adopted_series {
            for season in &series.seasons {
                for ep in &season.episodes {
                    paths.insert(ep.file_path.to_string_lossy().into_owned());
                }
            }
        }
        paths
    }
}

/// Walks existing `/movies` and `/tv` trees and produces deterministic [`DiskScanReport`]s.
pub struct LibraryDiskScanner {
    files: Arc<dyn FileOps>,
    metadata: Vec<Arc<dyn MetadataProvider>>,
    fetch_full_details: bool,
}

impl LibraryDiskScanner {
    /// Creates a scanner backed by `files` and an ordered list of metadata providers.
    pub fn new(files: Arc<dyn FileOps>, metadata: Vec<Arc<dyn MetadataProvider>>) -> Self {
        Self {
            files,
            metadata,
            fetch_full_details: false,
        }
    }

    /// Convenience constructor for a single [`MetadataProvider`].
    pub fn with_provider(files: Arc<dyn FileOps>, provider: Arc<dyn MetadataProvider>) -> Self {
        Self::new(files, vec![provider])
    }

    /// When enabled, follows `discover` search hits with a `details` call for richer fields.
    pub fn with_fetch_full_details(mut self, enabled: bool) -> Self {
        self.fetch_full_details = enabled;
        self
    }

    /// Scans optional `movies_root` and `series_root`, skipping any path in `already_tracked_paths`.
    pub async fn scan(
        &self,
        movies_root: Option<&Path>,
        series_root: Option<&Path>,
        already_tracked_paths: &HashSet<String>,
    ) -> Result<DiskScanReport, CoreError> {
        let tracked_lookup = build_tracked_lookup(already_tracked_paths);
        let mut resolver = FolderMetadataResolver::new(&self.metadata, self.fetch_full_details);
        let mut report = DiskScanReport::default();

        if let Some(root) = movies_root.filter(|p| !p.as_os_str().is_empty()) {
            self.scan_movies_into(root, &tracked_lookup, &mut resolver, &mut report)
                .await?;
        }
        if let Some(root) = series_root.filter(|p| !p.as_os_str().is_empty()) {
            self.scan_series_into(root, &tracked_lookup, &mut resolver, &mut report)
                .await?;
        }

        report
            .adopted_movies
            .sort_by(|a, b| a.file_path.cmp(&b.file_path));
        report.adopted_series.sort_by(|a, b| {
            a.folder_path
                .cmp(&b.folder_path)
                .then_with(|| a.metadata.media.title.cmp(&b.metadata.media.title))
        });
        report.unmatched_files.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(report)
    }

    /// Scans only `movies_root`.
    pub async fn scan_movies(
        &self,
        movies_root: &Path,
        already_tracked_paths: &HashSet<String>,
    ) -> Result<DiskScanReport, CoreError> {
        self.scan(Some(movies_root), None, already_tracked_paths)
            .await
    }

    /// Scans only `series_root`.
    pub async fn scan_series(
        &self,
        series_root: &Path,
        already_tracked_paths: &HashSet<String>,
    ) -> Result<DiskScanReport, CoreError> {
        self.scan(None, Some(series_root), already_tracked_paths)
            .await
    }

    async fn scan_movies_into(
        &self,
        movies_root: &Path,
        tracked_lookup: &HashSet<String>,
        resolver: &mut FolderMetadataResolver<'_>,
        report: &mut DiskScanReport,
    ) -> Result<(), CoreError> {
        let raw_files = self.files.list_files(movies_root).await?;
        let part = partition_root_files(movies_root, raw_files, tracked_lookup);
        report.skipped_tracked += part.skipped_tracked;

        for (video_path, size_bytes) in part.videos {
            let entry = parse_movie_entry(movies_root, &video_path);
            let cache_key = build_cache_key(
                MediaKind::Movie,
                entry.is_dedicated_folder,
                &entry.folder_path,
                entry.title.as_deref(),
                entry.year,
                &entry.ids,
            );
            let target = ResolveTarget {
                kind: MediaKind::Movie,
                cache_key,
                title: entry.title.as_deref(),
                year: entry.year,
                ids: &entry.ids,
            };

            match resolver.resolve(target).await {
                Ok(metadata) => {
                    let sidecar_subtitles = match_sidecar_subtitles(
                        &video_path,
                        &part.video_stems_by_dir,
                        &part.subtitles_by_dir,
                    );
                    report.adopted_movies.push(ScannedMovie {
                        metadata,
                        folder_path: entry.folder_path,
                        file_path: video_path,
                        size_bytes,
                        quality: entry.quality,
                        sidecar_subtitles,
                    });
                }
                Err(reason) => report.unmatched_files.push(UnmatchedDiskFile {
                    path: video_path,
                    media_kind: MediaKind::Movie,
                    parsed_title: entry.title,
                    parsed_year: entry.year,
                    external_ids: entry.ids,
                    reason,
                }),
            }
        }
        Ok(())
    }

    async fn scan_series_into(
        &self,
        series_root: &Path,
        tracked_lookup: &HashSet<String>,
        resolver: &mut FolderMetadataResolver<'_>,
        report: &mut DiskScanReport,
    ) -> Result<(), CoreError> {
        let raw_files = self.files.list_files(series_root).await?;
        let part = partition_root_files(series_root, raw_files, tracked_lookup);
        report.skipped_tracked += part.skipped_tracked;

        let mut grouped: BTreeMap<SeriesGroupKey, SeriesAccumulator> = BTreeMap::new();
        for (video_path, size_bytes) in &part.videos {
            process_series_candidate(
                series_root,
                video_path,
                *size_bytes,
                &part,
                resolver,
                &mut grouped,
                report,
            )
            .await;
        }

        report
            .adopted_series
            .extend(grouped.into_values().map(SeriesAccumulator::finish));
        Ok(())
    }
}

async fn process_series_candidate(
    series_root: &Path,
    video_path: &Path,
    size_bytes: u64,
    part: &filter::PartitionedFiles,
    resolver: &mut FolderMetadataResolver<'_>,
    grouped: &mut BTreeMap<SeriesGroupKey, SeriesAccumulator>,
    report: &mut DiskScanReport,
) {
    let entry = parse_series_entry(series_root, video_path);
    let Some((season_num, covered_episodes)) = entry.episode_span.clone() else {
        report.unmatched_files.push(UnmatchedDiskFile {
            path: video_path.to_path_buf(),
            media_kind: MediaKind::Series,
            parsed_title: entry.title,
            parsed_year: entry.year,
            external_ids: entry.ids,
            reason: UnmatchedReason::MissingEpisodeNumber,
        });
        return;
    };

    let cache_key = build_cache_key(
        MediaKind::Series,
        entry.is_dedicated_folder,
        &entry.series_folder_path,
        entry.title.as_deref(),
        entry.year,
        &entry.ids,
    );
    let target = ResolveTarget {
        kind: MediaKind::Series,
        cache_key,
        title: entry.title.as_deref(),
        year: entry.year,
        ids: &entry.ids,
    };

    match resolver.resolve(target).await {
        Ok(metadata) => {
            let sidecars = match_sidecar_subtitles(
                video_path,
                &part.video_stems_by_dir,
                &part.subtitles_by_dir,
            );
            let group_key = SeriesGroupKey::new(&entry.series_folder_path, &metadata);
            let acc = grouped
                .entry(group_key)
                .or_insert_with(|| SeriesAccumulator::new(metadata, entry.series_folder_path));
            acc.insert_episodes(
                season_num,
                covered_episodes,
                video_path.to_path_buf(),
                size_bytes,
                entry.quality,
                sidecars,
            );
        }
        Err(reason) => report.unmatched_files.push(UnmatchedDiskFile {
            path: video_path.to_path_buf(),
            media_kind: MediaKind::Series,
            parsed_title: entry.title,
            parsed_year: entry.year,
            external_ids: entry.ids,
            reason,
        }),
    }
}

fn build_cache_key(
    kind: MediaKind,
    is_dedicated_folder: bool,
    folder_path: &Path,
    title: Option<&str>,
    year: Option<u16>,
    ids: &ExternalIds,
) -> MetadataCacheKey {
    if is_dedicated_folder {
        MetadataCacheKey::Folder(folder_path.to_path_buf())
    } else {
        MetadataCacheKey::Loose {
            kind,
            title_key: title.unwrap_or_default().to_lowercase(),
            year,
            ids: ids.clone(),
        }
    }
}

/// Deterministic grouping key for assembling episodes into a [`ScannedSeries`].
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct SeriesGroupKey {
    folder_path: PathBuf,
    tmdb: Option<u32>,
    tvdb: Option<u32>,
    title: String,
}

impl SeriesGroupKey {
    fn new(folder_path: &Path, metadata: &MediaDetails) -> Self {
        Self {
            folder_path: folder_path.to_path_buf(),
            tmdb: metadata.media.ids.tmdb,
            tvdb: metadata.media.ids.tvdb,
            title: metadata.media.title.clone(),
        }
    }
}

struct SeriesAccumulator {
    metadata: MediaDetails,
    folder_path: PathBuf,
    seasons: BTreeMap<u32, BTreeMap<u32, ScannedEpisode>>,
}

impl SeriesAccumulator {
    fn new(metadata: MediaDetails, folder_path: PathBuf) -> Self {
        Self {
            metadata,
            folder_path,
            seasons: BTreeMap::new(),
        }
    }

    fn insert_episodes(
        &mut self,
        season_number: u32,
        covered_episodes: Vec<u32>,
        file_path: PathBuf,
        size_bytes: u64,
        quality: QualityAttributes,
        sidecar_subtitles: Vec<SidecarSubtitle>,
    ) {
        let season_map = self.seasons.entry(season_number).or_default();
        for &ep_num in &covered_episodes {
            let candidate = ScannedEpisode {
                season_number,
                episode_number: ep_num,
                covered_episodes: covered_episodes.clone(),
                file_path: file_path.clone(),
                size_bytes,
                quality: quality.clone(),
                sidecar_subtitles: sidecar_subtitles.clone(),
            };
            let replace = match season_map.get(&ep_num) {
                None => true,
                Some(existing) => is_better_episode(&candidate, existing),
            };
            if replace {
                season_map.insert(ep_num, candidate);
            }
        }
    }

    fn finish(self) -> ScannedSeries {
        let mut seasons = Vec::with_capacity(self.seasons.len());
        for (season_number, episodes_map) in self.seasons {
            let season_info = self
                .metadata
                .seasons
                .iter()
                .find(|s| s.number == season_number)
                .cloned();
            seasons.push(ScannedSeason {
                season_number,
                season_info,
                episodes: episodes_map.into_values().collect(),
            });
        }
        ScannedSeries {
            metadata: self.metadata,
            folder_path: self.folder_path,
            seasons,
        }
    }
}

fn is_better_episode(candidate: &ScannedEpisode, existing: &ScannedEpisode) -> bool {
    (
        candidate.quality.total_score(),
        candidate.size_bytes,
        &existing.file_path,
    ) > (
        existing.quality.total_score(),
        existing.size_bytes,
        &candidate.file_path,
    )
}
