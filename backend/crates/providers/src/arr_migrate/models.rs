//! Public snapshot/preview types and `/api/v3/` wire deserializers for 1-click
//! external Sonarr (v3/v4) and Radarr (v3/v5) library migration.

use std::collections::HashMap;

use flasharr_core::ports::LibraryKind;
use serde::{Deserialize, Serialize};

/// External `*arr` application kind to migrate from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArrSourceKind {
    Radarr,
    Sonarr,
}

impl ArrSourceKind {
    /// Human-readable application name for logs and error messages.
    pub fn display_name(self) -> &'static str {
        match self {
            Self::Radarr => "Radarr",
            Self::Sonarr => "Sonarr",
        }
    }

    /// Corresponding Flasharr [`LibraryKind`].
    pub fn library_kind(self) -> LibraryKind {
        match self {
            Self::Radarr => LibraryKind::Radarr,
            Self::Sonarr => LibraryKind::Sonarr,
        }
    }
}

/// Remote instance metadata read from `GET /api/v3/system/status`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MigratedSystemInfo {
    pub app_name: Option<String>,
    pub instance_name: Option<String>,
    pub version: String,
    pub branch: Option<String>,
    pub os_name: Option<String>,
}

/// Dry-run migration summary returned by [`super::ArrMigrationClient::preview`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArrMigrationPreview {
    pub source_kind: ArrSourceKind,
    pub system: MigratedSystemInfo,
    pub root_folder_count: usize,
    pub root_folders: Vec<String>,
    pub quality_profile_count: usize,
    pub tag_count: usize,
    pub movie_count: usize,
    pub series_count: usize,
    pub episode_count: usize,
    pub monitored_count: usize,
    pub existing_file_count: usize,
    pub total_size_bytes: u64,
}

/// Complete exported library snapshot ready to import into Flasharr's embedded
/// catalog.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ArrMigrationSnapshot {
    pub source_kind: ArrSourceKind,
    pub system: MigratedSystemInfo,
    pub path_mappings: Vec<(String, String)>,
    pub root_folders: Vec<MigratedRootFolder>,
    pub quality_profiles: Vec<MigratedQualityProfile>,
    pub tags: Vec<MigratedTag>,
    pub movies: Vec<MigratedMovie>,
    pub series: Vec<MigratedSeries>,
}

/// Root folder exported from `/api/v3/rootfolder`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MigratedRootFolder {
    pub id: i64,
    /// Container-mapped path for Flasharr.
    pub path: String,
    /// Original path reported by the external instance.
    pub original_path: String,
    pub accessible: bool,
    pub free_space_bytes: Option<i64>,
}

/// Quality profile exported from `/api/v3/qualityprofile`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MigratedQualityProfile {
    pub id: i64,
    pub name: String,
    pub upgrade_allowed: bool,
    pub cutoff_id: Option<i64>,
    pub cutoff_name: Option<String>,
    pub min_format_score: i32,
    pub cutoff_format_score: i32,
    pub allowed_qualities: Vec<String>,
}

/// Tag exported from `/api/v3/tag`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MigratedTag {
    pub id: i64,
    pub label: String,
}

/// Radarr movie collection reference.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MigratedCollection {
    pub tmdb_id: Option<u32>,
    pub title: String,
}

/// Parsed quality metadata attached to an on-disk media file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MigratedQualityInfo {
    pub id: Option<i64>,
    pub name: Option<String>,
    pub source: Option<String>,
    pub resolution: Option<u32>,
    pub revision_version: u32,
    pub is_repack: bool,
}

/// Stream/codec summary reported by Sonarr/Radarr `mediaInfo`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MigratedMediaStreamInfo {
    pub video_codec: Option<String>,
    pub video_dynamic_range: Option<String>,
    pub audio_codec: Option<String>,
    pub audio_languages: Option<String>,
    pub subtitle_languages: Option<String>,
}

/// An on-disk movie or episode file exported from Radarr/Sonarr.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MigratedMediaFile {
    pub id: i64,
    /// Container-mapped full file path.
    pub path: String,
    /// Original full file path prior to mapping.
    pub original_path: String,
    pub relative_path: Option<String>,
    pub size_bytes: u64,
    pub quality: Option<MigratedQualityInfo>,
    pub media_info: Option<MigratedMediaStreamInfo>,
    pub languages: Vec<String>,
    pub release_group: Option<String>,
    pub scene_name: Option<String>,
    pub edition: Option<String>,
    pub date_added: Option<String>,
}

/// Type alias for Radarr movie files.
pub type MigratedMovieFile = MigratedMediaFile;
/// Type alias for Sonarr episode files.
pub type MigratedEpisodeFile = MigratedMediaFile;

/// One movie exported from Radarr `GET /api/v3/movie`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MigratedMovie {
    pub source_id: i64,
    pub tmdb_id: u32,
    pub imdb_id: Option<String>,
    pub title: String,
    pub original_title: Option<String>,
    pub sort_title: Option<String>,
    pub title_slug: Option<String>,
    pub year: u16,
    pub runtime_minutes: Option<u32>,
    pub overview: Option<String>,
    pub status: Option<String>,
    pub minimum_availability: Option<String>,
    pub monitored: bool,
    pub has_file: bool,
    pub path: Option<String>,
    pub root_folder_path: Option<String>,
    pub quality_profile_id: i64,
    pub quality_profile_name: Option<String>,
    pub tag_ids: Vec<i64>,
    pub tags: Vec<String>,
    pub genres: Vec<String>,
    pub rating: Option<f32>,
    pub poster_url: Option<String>,
    pub in_cinemas: Option<String>,
    pub digital_release: Option<String>,
    pub physical_release: Option<String>,
    pub size_on_disk_bytes: u64,
    pub collection: Option<MigratedCollection>,
    pub movie_file: Option<MigratedMovieFile>,
}

/// Season summary on a migrated Sonarr series.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MigratedSeason {
    pub season_number: u32,
    pub monitored: bool,
    pub episode_count: u32,
    pub episode_file_count: u32,
    pub total_episode_count: u32,
    pub size_on_disk_bytes: u64,
}

/// Episode exported from Sonarr `GET /api/v3/episode?seriesId=...`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MigratedEpisode {
    pub source_id: i64,
    pub tvdb_id: Option<u32>,
    pub season_number: u32,
    pub episode_number: u32,
    pub absolute_episode_number: Option<u32>,
    pub title: String,
    pub overview: Option<String>,
    pub air_date: Option<String>,
    pub air_date_utc: Option<String>,
    pub runtime_minutes: Option<u32>,
    pub monitored: bool,
    pub has_file: bool,
    pub episode_file_id: Option<i64>,
    pub file: Option<MigratedEpisodeFile>,
}

/// Series exported from Sonarr `GET /api/v3/series` + episodes + episode files.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MigratedSeries {
    pub source_id: i64,
    pub tvdb_id: u32,
    pub tmdb_id: Option<u32>,
    pub imdb_id: Option<String>,
    pub tvmaze_id: Option<u32>,
    pub title: String,
    pub sort_title: Option<String>,
    pub title_slug: Option<String>,
    pub year: u16,
    pub series_type: Option<String>,
    pub status: Option<String>,
    pub overview: Option<String>,
    pub network: Option<String>,
    pub runtime_minutes: Option<u32>,
    pub monitored: bool,
    pub season_folder: bool,
    pub use_scene_numbering: bool,
    pub path: Option<String>,
    pub root_folder_path: Option<String>,
    pub quality_profile_id: i64,
    pub quality_profile_name: Option<String>,
    pub tag_ids: Vec<i64>,
    pub tags: Vec<String>,
    pub genres: Vec<String>,
    pub rating: Option<f32>,
    pub poster_url: Option<String>,
    pub size_on_disk_bytes: u64,
    pub seasons: Vec<MigratedSeason>,
    pub episodes: Vec<MigratedEpisode>,
    pub episode_files: Vec<MigratedEpisodeFile>,
}

/// Translates `path` using the longest matching `(from_prefix, to_prefix)` pair
/// in `path_mappings`, respecting directory boundaries so `/tv` never rewrites
/// `/tv-anime`.
pub fn apply_path_mappings(path: &str, path_mappings: &[(String, String)]) -> String {
    let mut best_match: Option<(usize, &str, &str)> = None;
    for (from_raw, to_raw) in path_mappings {
        let from_trimmed = from_raw.trim();
        let to_trimmed = to_raw.trim();
        if from_trimmed.is_empty() || to_trimmed.is_empty() {
            continue;
        }
        let from_clean = normalize_prefix(from_trimmed);
        let to_clean = normalize_prefix(to_trimmed);
        if let Some(remainder) = strip_path_prefix(path, from_clean) {
            let score = from_clean.len();
            if best_match.is_none_or(|(best_len, _, _)| score > best_len) {
                best_match = Some((score, to_clean, remainder));
            }
        }
    }
    let Some((_, to_clean, remainder)) = best_match else {
        return path.to_owned();
    };
    if remainder.is_empty() {
        to_clean.to_owned()
    } else if to_clean == "/" {
        remainder.to_owned()
    } else {
        format!("{to_clean}{remainder}")
    }
}

fn normalize_prefix(prefix: &str) -> &str {
    if prefix == "/" {
        return "/";
    }
    let stripped = prefix.trim_end_matches('/');
    if stripped.is_empty() {
        "/"
    } else {
        stripped
    }
}

fn strip_path_prefix<'a>(path: &'a str, prefix: &str) -> Option<&'a str> {
    if prefix == "/" {
        if path == "/" {
            return Some("");
        }
        return if path.starts_with('/') {
            Some(path)
        } else {
            None
        };
    }
    let rest = path.strip_prefix(prefix)?;
    if rest.is_empty() || rest == "/" {
        Some("")
    } else if rest.starts_with('/') {
        Some(rest)
    } else {
        None
    }
}

// ---------------------------------------------------------------------------
// Internal `/api/v3/` wire models and conversion helpers
// ---------------------------------------------------------------------------

const fn default_true() -> bool {
    true
}

fn clean_opt(value: Option<String>) -> Option<String> {
    value.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty())
}

fn non_zero_u32(value: Option<i64>) -> Option<u32> {
    value.and_then(|v| u32::try_from(v).ok()).filter(|&v| v > 0)
}

fn non_neg_u64(value: Option<i64>) -> u64 {
    value.and_then(|v| u64::try_from(v).ok()).unwrap_or(0)
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WireSystemStatus {
    #[serde(default)]
    pub app_name: Option<String>,
    #[serde(default)]
    pub instance_name: Option<String>,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub branch: Option<String>,
    #[serde(default)]
    pub os_name: Option<String>,
}

impl WireSystemStatus {
    pub fn into_migrated(self) -> MigratedSystemInfo {
        MigratedSystemInfo {
            app_name: clean_opt(self.app_name),
            instance_name: clean_opt(self.instance_name),
            version: self.version.trim().to_owned(),
            branch: clean_opt(self.branch),
            os_name: clean_opt(self.os_name),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WireRootFolder {
    #[serde(default)]
    pub id: i64,
    pub path: String,
    #[serde(default = "default_true")]
    pub accessible: bool,
    #[serde(default)]
    pub free_space: Option<i64>,
}

impl WireRootFolder {
    pub fn into_migrated(self, mappings: &[(String, String)]) -> MigratedRootFolder {
        let original_path = self.path.trim().to_owned();
        let path = apply_path_mappings(&original_path, mappings);
        MigratedRootFolder {
            id: self.id,
            path,
            original_path,
            accessible: self.accessible,
            free_space_bytes: self.free_space,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WireQualityProfile {
    pub id: i64,
    pub name: String,
    #[serde(default)]
    pub upgrade_allowed: bool,
    #[serde(default)]
    pub cutoff: Option<i64>,
    #[serde(default)]
    pub min_format_score: i32,
    #[serde(default)]
    pub cutoff_format_score: i32,
    #[serde(default)]
    pub items: Vec<WireQualityProfileItem>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WireQualityProfileItem {
    #[serde(default)]
    pub id: Option<i64>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub allowed: bool,
    #[serde(default)]
    pub quality: Option<WireQualityLeaf>,
    #[serde(default)]
    pub items: Vec<WireQualityProfileItem>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WireQualityLeaf {
    #[serde(default)]
    pub id: Option<i64>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    pub resolution: Option<u32>,
}

impl WireQualityProfile {
    pub fn into_migrated(self) -> MigratedQualityProfile {
        let mut allowed_qualities = Vec::new();
        collect_allowed_qualities(&self.items, &mut allowed_qualities);
        let cutoff_name = self
            .cutoff
            .and_then(|cid| find_quality_name_by_id(&self.items, cid));
        MigratedQualityProfile {
            id: self.id,
            name: self.name,
            upgrade_allowed: self.upgrade_allowed,
            cutoff_id: self.cutoff,
            cutoff_name,
            min_format_score: self.min_format_score,
            cutoff_format_score: self.cutoff_format_score,
            allowed_qualities,
        }
    }
}

fn collect_allowed_qualities(items: &[WireQualityProfileItem], out: &mut Vec<String>) {
    for item in items {
        if !item.allowed {
            continue;
        }
        if !item.items.is_empty() {
            collect_allowed_qualities(&item.items, out);
        } else if let Some(name) = item
            .quality
            .as_ref()
            .and_then(|q| q.name.as_deref())
            .or(item.name.as_deref())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            out.push(name.to_owned());
        }
    }
}

fn find_quality_name_by_id(items: &[WireQualityProfileItem], target_id: i64) -> Option<String> {
    for item in items {
        if item.id == Some(target_id) {
            if let Some(name) = clean_opt(item.name.clone()) {
                return Some(name);
            }
        }
        if let Some(leaf) = &item.quality {
            if leaf.id == Some(target_id) {
                if let Some(name) = clean_opt(leaf.name.clone()) {
                    return Some(name);
                }
            }
        }
        if let Some(found) = find_quality_name_by_id(&item.items, target_id) {
            return Some(found);
        }
    }
    None
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WireTag {
    pub id: i64,
    pub label: String,
}

impl WireTag {
    pub fn into_migrated(self) -> MigratedTag {
        MigratedTag {
            id: self.id,
            label: self.label,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WireRatings {
    #[serde(default)]
    pub value: Option<f32>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WireImage {
    #[serde(default)]
    pub cover_type: Option<String>,
    #[serde(default)]
    pub remote_url: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WireLanguage {
    #[serde(default)]
    pub name: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WireRevision {
    #[serde(default)]
    pub version: Option<u32>,
    #[serde(default)]
    pub is_repack: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WireQualityWrapper {
    #[serde(default)]
    pub quality: Option<WireQualityLeaf>,
    #[serde(default)]
    pub revision: Option<WireRevision>,
}

impl WireQualityWrapper {
    fn into_migrated(self) -> MigratedQualityInfo {
        let (id, name, source, resolution) = match self.quality {
            Some(q) => (q.id, clean_opt(q.name), clean_opt(q.source), q.resolution),
            None => (None, None, None, None),
        };
        let revision_version = self.revision.as_ref().and_then(|r| r.version).unwrap_or(1);
        let is_repack = self
            .revision
            .as_ref()
            .and_then(|r| r.is_repack)
            .unwrap_or(false);
        MigratedQualityInfo {
            id,
            name,
            source,
            resolution,
            revision_version,
            is_repack,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WireMediaInfo {
    #[serde(default)]
    pub video_codec: Option<String>,
    #[serde(default)]
    pub video_dynamic_range_type: Option<String>,
    #[serde(default)]
    pub video_dynamic_range: Option<String>,
    #[serde(default)]
    pub audio_codec: Option<String>,
    #[serde(default)]
    pub audio_languages: Option<String>,
    #[serde(default)]
    pub subtitles: Option<String>,
}

impl WireMediaInfo {
    fn into_migrated(self) -> MigratedMediaStreamInfo {
        MigratedMediaStreamInfo {
            video_codec: clean_opt(self.video_codec),
            video_dynamic_range: clean_opt(self.video_dynamic_range_type)
                .or_else(|| clean_opt(self.video_dynamic_range)),
            audio_codec: clean_opt(self.audio_codec),
            audio_languages: clean_opt(self.audio_languages),
            subtitle_languages: clean_opt(self.subtitles),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WireMediaFile {
    pub id: i64,
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub relative_path: Option<String>,
    #[serde(default)]
    pub size: Option<i64>,
    #[serde(default)]
    pub quality: Option<WireQualityWrapper>,
    #[serde(default)]
    pub media_info: Option<WireMediaInfo>,
    #[serde(default)]
    pub languages: Vec<WireLanguage>,
    #[serde(default)]
    pub language: Option<WireLanguage>,
    #[serde(default)]
    pub release_group: Option<String>,
    #[serde(default)]
    pub scene_name: Option<String>,
    #[serde(default)]
    pub edition: Option<String>,
    #[serde(default)]
    pub date_added: Option<String>,
}

impl WireMediaFile {
    pub fn into_migrated(
        self,
        parent_raw_path: Option<&str>,
        mappings: &[(String, String)],
    ) -> MigratedMediaFile {
        let relative_path = clean_opt(self.relative_path);
        let original_path =
            resolve_file_path(clean_opt(self.path), parent_raw_path, &relative_path);
        let path = if original_path.is_empty() {
            String::new()
        } else {
            apply_path_mappings(&original_path, mappings)
        };
        let mut languages: Vec<String> = self
            .languages
            .into_iter()
            .filter_map(|l| clean_opt(l.name))
            .collect();
        if languages.is_empty() {
            if let Some(single) = self.language.and_then(|l| clean_opt(l.name)) {
                languages.push(single);
            }
        }
        MigratedMediaFile {
            id: self.id,
            path,
            original_path,
            relative_path,
            size_bytes: non_neg_u64(self.size),
            quality: self.quality.map(WireQualityWrapper::into_migrated),
            media_info: self.media_info.map(WireMediaInfo::into_migrated),
            languages,
            release_group: clean_opt(self.release_group),
            scene_name: clean_opt(self.scene_name),
            edition: clean_opt(self.edition),
            date_added: clean_opt(self.date_added),
        }
    }
}

fn resolve_file_path(
    explicit_path: Option<String>,
    parent_raw_path: Option<&str>,
    relative_path: &Option<String>,
) -> String {
    if let Some(explicit) = explicit_path {
        return explicit;
    }
    match (parent_raw_path, relative_path.as_deref()) {
        (Some(parent), Some(rel)) if !parent.is_empty() => {
            format!(
                "{}/{}",
                parent.trim_end_matches('/'),
                rel.trim_start_matches('/')
            )
        }
        (_, Some(rel)) => rel.to_owned(),
        _ => String::new(),
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WireCollection {
    #[serde(default)]
    pub tmdb_id: Option<i64>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
}

impl WireCollection {
    fn into_migrated(self) -> Option<MigratedCollection> {
        let title = clean_opt(self.title).or_else(|| clean_opt(self.name))?;
        Some(MigratedCollection {
            tmdb_id: non_zero_u32(self.tmdb_id),
            title,
        })
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WireMovie {
    pub id: i64,
    #[serde(default)]
    pub tmdb_id: Option<i64>,
    #[serde(default)]
    pub imdb_id: Option<String>,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub original_title: Option<String>,
    #[serde(default)]
    pub sort_title: Option<String>,
    #[serde(default)]
    pub title_slug: Option<String>,
    #[serde(default)]
    pub year: i32,
    #[serde(default)]
    pub runtime: Option<i32>,
    #[serde(default)]
    pub overview: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub minimum_availability: Option<String>,
    #[serde(default)]
    pub monitored: bool,
    #[serde(default)]
    pub has_file: bool,
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub root_folder_path: Option<String>,
    #[serde(default)]
    pub quality_profile_id: i64,
    #[serde(default)]
    pub tags: Vec<i64>,
    #[serde(default)]
    pub genres: Vec<String>,
    #[serde(default)]
    pub ratings: Option<WireRatings>,
    #[serde(default)]
    pub images: Vec<WireImage>,
    #[serde(default)]
    pub remote_poster: Option<String>,
    #[serde(default)]
    pub in_cinemas: Option<String>,
    #[serde(default)]
    pub digital_release: Option<String>,
    #[serde(default)]
    pub physical_release: Option<String>,
    #[serde(default)]
    pub size_on_disk: Option<i64>,
    #[serde(default)]
    pub collection: Option<WireCollection>,
    #[serde(default)]
    pub movie_file: Option<WireMediaFile>,
}

/// Shared lookup tables passed when converting wire movies or series.
pub(crate) struct LookupContext<'a> {
    pub root_folders: &'a [MigratedRootFolder],
    pub profile_names: &'a HashMap<i64, String>,
    pub tag_names: &'a HashMap<i64, String>,
    pub path_mappings: &'a [(String, String)],
}

impl WireMovie {
    pub fn has_existing_file(&self) -> bool {
        self.has_file || self.movie_file.is_some()
    }

    pub fn disk_bytes(&self) -> u64 {
        let reported = non_neg_u64(self.size_on_disk);
        if reported > 0 {
            reported
        } else {
            self.movie_file
                .as_ref()
                .map_or(0, |mf| non_neg_u64(mf.size))
        }
    }

    pub fn into_migrated(self, ctx: &LookupContext<'_>) -> MigratedMovie {
        let raw_size = self.disk_bytes();
        let raw_path = clean_opt(self.path);
        let mapped_path = raw_path
            .as_deref()
            .map(|p| apply_path_mappings(p, ctx.path_mappings));
        let root_folder_path = resolve_root_folder(
            clean_opt(self.root_folder_path),
            raw_path.as_deref(),
            ctx.root_folders,
            ctx.path_mappings,
        );
        let movie_file = self
            .movie_file
            .map(|mf| mf.into_migrated(raw_path.as_deref(), ctx.path_mappings));
        let has_file = self.has_file || movie_file.is_some();
        let size_on_disk_bytes = if raw_size > 0 {
            raw_size
        } else {
            movie_file.as_ref().map_or(0, |mf| mf.size_bytes)
        };
        let poster_url = resolve_poster(self.remote_poster, &self.images);
        let tags = resolve_tags(&self.tags, ctx.tag_names);
        MigratedMovie {
            source_id: self.id,
            tmdb_id: non_zero_u32(self.tmdb_id).unwrap_or(0),
            imdb_id: clean_opt(self.imdb_id),
            title: self.title,
            original_title: clean_opt(self.original_title),
            sort_title: clean_opt(self.sort_title),
            title_slug: clean_opt(self.title_slug),
            year: u16::try_from(self.year).unwrap_or(0),
            runtime_minutes: self
                .runtime
                .and_then(|r| u32::try_from(r).ok())
                .filter(|&r| r > 0),
            overview: clean_opt(self.overview),
            status: clean_opt(self.status),
            minimum_availability: clean_opt(self.minimum_availability),
            monitored: self.monitored,
            has_file,
            path: mapped_path,
            root_folder_path,
            quality_profile_id: self.quality_profile_id,
            quality_profile_name: ctx.profile_names.get(&self.quality_profile_id).cloned(),
            tag_ids: self.tags,
            tags,
            genres: self.genres,
            rating: self.ratings.and_then(|r| r.value),
            poster_url,
            in_cinemas: clean_opt(self.in_cinemas),
            digital_release: clean_opt(self.digital_release),
            physical_release: clean_opt(self.physical_release),
            size_on_disk_bytes,
            collection: self.collection.and_then(WireCollection::into_migrated),
            movie_file,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WireSeriesStatistics {
    #[serde(default)]
    pub episode_file_count: u32,
    #[serde(default)]
    pub episode_count: u32,
    #[serde(default)]
    pub total_episode_count: u32,
    #[serde(default)]
    pub size_on_disk: Option<i64>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WireSeason {
    pub season_number: u32,
    #[serde(default)]
    pub monitored: bool,
    #[serde(default)]
    pub statistics: Option<WireSeriesStatistics>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WireSeries {
    pub id: i64,
    #[serde(default)]
    pub tvdb_id: Option<i64>,
    #[serde(default)]
    pub tmdb_id: Option<i64>,
    #[serde(default)]
    pub imdb_id: Option<String>,
    #[serde(default)]
    pub tv_maze_id: Option<i64>,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub sort_title: Option<String>,
    #[serde(default)]
    pub title_slug: Option<String>,
    #[serde(default)]
    pub year: i32,
    #[serde(default)]
    pub series_type: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub overview: Option<String>,
    #[serde(default)]
    pub network: Option<String>,
    #[serde(default)]
    pub runtime: Option<i32>,
    #[serde(default)]
    pub monitored: bool,
    #[serde(default = "default_true")]
    pub season_folder: bool,
    #[serde(default)]
    pub use_scene_numbering: bool,
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub root_folder_path: Option<String>,
    #[serde(default)]
    pub quality_profile_id: i64,
    #[serde(default)]
    pub tags: Vec<i64>,
    #[serde(default)]
    pub genres: Vec<String>,
    #[serde(default)]
    pub ratings: Option<WireRatings>,
    #[serde(default)]
    pub images: Vec<WireImage>,
    #[serde(default)]
    pub remote_poster: Option<String>,
    #[serde(default)]
    pub seasons: Vec<WireSeason>,
    #[serde(default)]
    pub statistics: Option<WireSeriesStatistics>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WireEpisode {
    #[serde(default)]
    pub id: i64,
    #[serde(default)]
    pub tvdb_id: Option<i64>,
    pub season_number: u32,
    pub episode_number: u32,
    #[serde(default)]
    pub absolute_episode_number: Option<u32>,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub overview: Option<String>,
    #[serde(default)]
    pub air_date: Option<String>,
    #[serde(default)]
    pub air_date_utc: Option<String>,
    #[serde(default)]
    pub runtime: Option<i32>,
    #[serde(default)]
    pub monitored: bool,
    #[serde(default)]
    pub has_file: bool,
    #[serde(default)]
    pub episode_file_id: Option<i64>,
}

impl WireSeries {
    pub fn into_migrated(
        self,
        wire_episodes: Vec<WireEpisode>,
        wire_files: Vec<WireMediaFile>,
        ctx: &LookupContext<'_>,
    ) -> MigratedSeries {
        let raw_path = clean_opt(self.path);
        let mapped_path = raw_path
            .as_deref()
            .map(|p| apply_path_mappings(p, ctx.path_mappings));
        let root_folder_path = resolve_root_folder(
            clean_opt(self.root_folder_path),
            raw_path.as_deref(),
            ctx.root_folders,
            ctx.path_mappings,
        );
        let (episodes, episode_files) = convert_series_episodes_and_files(
            wire_episodes,
            wire_files,
            raw_path.as_deref(),
            ctx.path_mappings,
        );
        let seasons = build_migrated_seasons(self.seasons, &episodes);
        let reported_size = self
            .statistics
            .as_ref()
            .map_or(0, |s| non_neg_u64(s.size_on_disk));
        let size_on_disk_bytes = if reported_size > 0 {
            reported_size
        } else {
            episode_files.iter().map(|f| f.size_bytes).sum()
        };
        let poster_url = resolve_poster(self.remote_poster, &self.images);
        let tags = resolve_tags(&self.tags, ctx.tag_names);
        MigratedSeries {
            source_id: self.id,
            tvdb_id: non_zero_u32(self.tvdb_id).unwrap_or(0),
            tmdb_id: non_zero_u32(self.tmdb_id),
            imdb_id: clean_opt(self.imdb_id),
            tvmaze_id: non_zero_u32(self.tv_maze_id),
            title: self.title,
            sort_title: clean_opt(self.sort_title),
            title_slug: clean_opt(self.title_slug),
            year: u16::try_from(self.year).unwrap_or(0),
            series_type: clean_opt(self.series_type),
            status: clean_opt(self.status),
            overview: clean_opt(self.overview),
            network: clean_opt(self.network),
            runtime_minutes: self
                .runtime
                .and_then(|r| u32::try_from(r).ok())
                .filter(|&r| r > 0),
            monitored: self.monitored,
            season_folder: self.season_folder,
            use_scene_numbering: self.use_scene_numbering,
            path: mapped_path,
            root_folder_path,
            quality_profile_id: self.quality_profile_id,
            quality_profile_name: ctx.profile_names.get(&self.quality_profile_id).cloned(),
            tag_ids: self.tags,
            tags,
            genres: self.genres,
            rating: self.ratings.and_then(|r| r.value),
            poster_url,
            size_on_disk_bytes,
            seasons,
            episodes,
            episode_files,
        }
    }
}

fn convert_series_episodes_and_files(
    wire_episodes: Vec<WireEpisode>,
    wire_files: Vec<WireMediaFile>,
    parent_raw_path: Option<&str>,
    path_mappings: &[(String, String)],
) -> (Vec<MigratedEpisode>, Vec<MigratedMediaFile>) {
    let episode_files: Vec<MigratedMediaFile> = wire_files
        .into_iter()
        .map(|ef| ef.into_migrated(parent_raw_path, path_mappings))
        .collect();
    let files_by_id: HashMap<i64, MigratedMediaFile> =
        episode_files.iter().map(|ef| (ef.id, ef.clone())).collect();
    let episodes: Vec<MigratedEpisode> = wire_episodes
        .into_iter()
        .map(|ep| convert_episode(ep, &files_by_id))
        .collect();
    (episodes, episode_files)
}

fn convert_episode(
    ep: WireEpisode,
    files_by_id: &HashMap<i64, MigratedMediaFile>,
) -> MigratedEpisode {
    let episode_file_id = ep.episode_file_id.filter(|&id| id > 0);
    let file = episode_file_id.and_then(|id| files_by_id.get(&id).cloned());
    let has_file = ep.has_file || file.is_some();
    MigratedEpisode {
        source_id: ep.id,
        tvdb_id: non_zero_u32(ep.tvdb_id),
        season_number: ep.season_number,
        episode_number: ep.episode_number,
        absolute_episode_number: ep.absolute_episode_number.filter(|&n| n > 0),
        title: ep.title,
        overview: clean_opt(ep.overview),
        air_date: clean_opt(ep.air_date),
        air_date_utc: clean_opt(ep.air_date_utc),
        runtime_minutes: ep
            .runtime
            .and_then(|r| u32::try_from(r).ok())
            .filter(|&r| r > 0),
        monitored: ep.monitored,
        has_file,
        episode_file_id,
        file,
    }
}

fn build_migrated_seasons(
    wire_seasons: Vec<WireSeason>,
    episodes: &[MigratedEpisode],
) -> Vec<MigratedSeason> {
    if !wire_seasons.is_empty() {
        return wire_seasons
            .into_iter()
            .map(|season| {
                let (ep_count, file_count, total_count, disk) = match season.statistics {
                    Some(st) => (
                        st.episode_count,
                        st.episode_file_count,
                        st.total_episode_count,
                        non_neg_u64(st.size_on_disk),
                    ),
                    None => summarize_season_from_episodes(season.season_number, episodes),
                };
                MigratedSeason {
                    season_number: season.season_number,
                    monitored: season.monitored,
                    episode_count: ep_count,
                    episode_file_count: file_count,
                    total_episode_count: total_count,
                    size_on_disk_bytes: disk,
                }
            })
            .collect();
    }
    let mut season_numbers: Vec<u32> = episodes.iter().map(|e| e.season_number).collect();
    season_numbers.sort_unstable();
    season_numbers.dedup();
    season_numbers
        .into_iter()
        .map(|sn| {
            let monitored = episodes
                .iter()
                .filter(|e| e.season_number == sn)
                .any(|e| e.monitored);
            let (ep_count, file_count, total_count, disk) =
                summarize_season_from_episodes(sn, episodes);
            MigratedSeason {
                season_number: sn,
                monitored,
                episode_count: ep_count,
                episode_file_count: file_count,
                total_episode_count: total_count,
                size_on_disk_bytes: disk,
            }
        })
        .collect()
}

fn summarize_season_from_episodes(
    season_number: u32,
    episodes: &[MigratedEpisode],
) -> (u32, u32, u32, u64) {
    let mut total: u32 = 0;
    let mut with_file: u32 = 0;
    let mut bytes: u64 = 0;
    for ep in episodes.iter().filter(|e| e.season_number == season_number) {
        total = total.saturating_add(1);
        if ep.has_file {
            with_file = with_file.saturating_add(1);
        }
        if let Some(f) = &ep.file {
            bytes = bytes.saturating_add(f.size_bytes);
        }
    }
    (total, with_file, total, bytes)
}

fn resolve_root_folder(
    explicit_root: Option<String>,
    raw_title_path: Option<&str>,
    root_folders: &[MigratedRootFolder],
    mappings: &[(String, String)],
) -> Option<String> {
    if let Some(root) = explicit_root {
        return Some(apply_path_mappings(&root, mappings));
    }
    let title_path = raw_title_path?;
    root_folders
        .iter()
        .filter(|rf| {
            let prefix = normalize_prefix(&rf.original_path);
            strip_path_prefix(title_path, prefix).is_some()
        })
        .max_by_key(|rf| rf.original_path.len())
        .map(|rf| rf.path.clone())
}

fn resolve_poster(remote_poster: Option<String>, images: &[WireImage]) -> Option<String> {
    if let Some(poster) = clean_opt(remote_poster) {
        return Some(poster);
    }
    images
        .iter()
        .find(|img| {
            img.cover_type
                .as_deref()
                .is_some_and(|kind| kind.eq_ignore_ascii_case("poster"))
        })
        .and_then(|img| clean_opt(img.remote_url.clone()).or_else(|| clean_opt(img.url.clone())))
}

fn resolve_tags(tag_ids: &[i64], tag_names: &HashMap<i64, String>) -> Vec<String> {
    tag_ids
        .iter()
        .filter_map(|id| tag_names.get(id).cloned())
        .collect()
}
