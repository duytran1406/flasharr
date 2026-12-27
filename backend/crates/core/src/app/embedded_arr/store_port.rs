//! Repository port, domain catalog records, and in-memory fake for Embedded Lite \*arr.
//!
//! Pure Rust with zero database or network dependencies (`ADR 0008` / `ADR 0019`).
//! `flasharr-store` implements [`EmbeddedCatalogStore`] against `0006_embedded_arr.sql`,
//! while unit tests run directly against [`FakeEmbeddedCatalogStore`].


use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use crate::{domain::CoreError, ports::LibraryKind};

/// Which on-disk media entity a [`CatalogFile`] belongs to.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CatalogMediaKind {
    #[default]
    Movie,
    Episode,
}

/// Target granularity of a [`WantedJob`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WantedTargetKind {
    #[default]
    Movie,
    Season,
    Episode,
}

/// Why a [`WantedJob`] is looking for a release.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WantedReason {
    #[default]
    Missing,
    CutoffUnmet,
    Upgrade,
    RetryAfterFail,
}

impl WantedReason {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Missing => "missing",
            Self::CutoffUnmet => "cutoff_unmet",
            Self::Upgrade => "upgrade",
            Self::RetryAfterFail => "retry_after_fail",
        }
    }
}

/// Lifecycle state of a [`WantedJob`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WantedState {
    #[default]
    WaitingAirDate,
    Wanted,
    Searching,
    Held,
    Grabbed,
    Paused,
}

impl WantedState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::WaitingAirDate => "waiting_air_date",
            Self::Wanted => "wanted",
            Self::Searching => "searching",
            Self::Held => "held",
            Self::Grabbed => "grabbed",
            Self::Paused => "paused",
        }
    }
}

/// Audit event recorded in `release_history`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HistoryEventType {
    Grabbed,
    #[default]
    Imported,
    Upgraded,
    Failed,
    Deleted,
    Ignored,
}

impl HistoryEventType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Grabbed => "grabbed",
            Self::Imported => "imported",
            Self::Upgraded => "upgraded",
            Self::Failed => "failed",
            Self::Deleted => "deleted",
            Self::Ignored => "ignored",
        }
    }
}

/// One root folder row (`library_root_folders`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogRootFolder {
    pub id: i64,
    pub kind: LibraryKind,
    pub path: String,
    pub created_at: i64,
}

/// Stored quality profile (`quality_profiles`). `id <= 0` creates a new row on save.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CatalogQualityProfile {
    pub id: i64,
    /// `None` means `'any'` (shared across Movies and Series).
    pub kind: Option<LibraryKind>,
    pub name: String,
    pub cutoff_quality: String,
    pub upgrade_allowed: bool,
    pub items: Vec<String>,
    pub rules_json: String,
    pub is_default: bool,
    pub created_at: i64,
    pub updated_at: i64,
}

/// Stored delay profile (`delay_profiles`). `id <= 0` creates a new row on save.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CatalogDelayProfile {
    pub id: i64,
    pub name: String,
    pub preferred_protocol: String,
    pub delay_seconds: u64,
    pub created_at: i64,
    pub updated_at: i64,
}

/// Stored tag (`library_tags`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogTag {
    pub id: i64,
    pub label: String,
    pub created_at: i64,
}

/// Stored movie collection (`library_collections`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CatalogCollection {
    pub id: i64,
    pub tmdb_id: u32,
    pub title: String,
    pub monitored: bool,
    pub root_folder_id: Option<i64>,
    pub quality_profile_id: Option<i64>,
    pub overview: Option<String>,
    pub poster: Option<String>,
    pub movie_ids: Vec<i64>,
    pub updated_at: i64,
}

/// Stored movie row (`library_movies`). `id <= 0` inserts a new movie on save.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CatalogMovie {
    pub id: i64,
    pub tmdb_id: u32,
    pub imdb_id: Option<String>,
    pub title: String,
    pub title_folded: String,
    pub original_title: Option<String>,
    pub aliases: Vec<String>,
    pub year: Option<u16>,
    pub runtime_minutes: Option<u32>,
    pub status: String,
    pub minimum_availability: String,
    pub release_date_ms: Option<i64>,
    pub digital_date_ms: Option<i64>,
    pub physical_date_ms: Option<i64>,
    pub overview: Option<String>,
    pub poster: Option<String>,
    pub backdrop: Option<String>,
    pub genres: Vec<String>,
    pub rating: Option<f32>,
    pub collection_id: Option<i64>,
    pub root_folder_id: i64,
    pub folder_path: String,
    pub quality_profile_id: i64,
    pub delay_profile_id: Option<i64>,
    pub tags: Vec<String>,
    pub monitored: bool,
    pub has_file: bool,
    pub cutoff_met: bool,
    pub size_on_disk: i64,
    pub refreshed_at: Option<i64>,
    pub created_at: i64,
    pub updated_at: i64,
}

/// Stored series row (`library_series`) enriched with episode/file rollups.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CatalogSeries {
    pub id: i64,
    pub tvdb_id: u32,
    pub tmdb_id: Option<u32>,
    pub imdb_id: Option<String>,
    pub title: String,
    pub title_folded: String,
    pub original_title: Option<String>,
    pub aliases: Vec<String>,
    pub year: Option<u16>,
    pub series_type: String,
    pub status: String,
    pub network: Option<String>,
    pub runtime_minutes: Option<u32>,
    pub overview: Option<String>,
    pub poster: Option<String>,
    pub backdrop: Option<String>,
    pub genres: Vec<String>,
    pub rating: Option<f32>,
    pub root_folder_id: i64,
    pub folder_path: String,
    pub season_folder: bool,
    pub quality_profile_id: i64,
    pub delay_profile_id: Option<i64>,
    pub tags: Vec<String>,
    pub monitored: bool,
    pub next_air_date_ms: Option<i64>,
    pub season_count: u32,
    pub episode_file_count: u32,
    pub total_episode_count: u32,
    pub coverage_episode_count: u32,
    pub coverage_file_count: u32,
    pub size_on_disk: i64,
    pub refreshed_at: Option<i64>,
    pub created_at: i64,
    pub updated_at: i64,
}

/// Stored season row (`library_seasons`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CatalogSeason {
    pub series_id: i64,
    pub season_number: u32,
    pub monitored: bool,
    pub poster: Option<String>,
    pub overview: Option<String>,
}

/// Stored episode row (`library_episodes`). `id == 0` before insert/sync.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CatalogEpisode {
    pub id: i64,
    pub series_id: i64,
    pub season_number: u32,
    pub episode_number: u32,
    pub absolute_number: Option<u32>,
    pub title: String,
    pub overview: Option<String>,
    pub air_date_ms: Option<i64>,
    pub air_date_utc: Option<String>,
    pub monitored: bool,
    pub has_file: bool,
    pub cutoff_met: bool,
    pub file_id: Option<i64>,
    pub updated_at: i64,
}

/// Stored on-disk media file row (`library_files`). `id == 0` before registration.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CatalogFile {
    pub id: i64,
    pub kind: CatalogMediaKind,
    pub movie_id: Option<i64>,
    pub series_id: Option<i64>,
    pub relative_path: String,
    pub absolute_path: String,
    pub size_bytes: i64,
    pub quality_name: String,
    pub quality_score: i32,
    pub custom_format_score: i32,
    pub resolution: Option<String>,
    pub source: Option<String>,
    pub video_codec: Option<String>,
    pub audio_codec: Option<String>,
    pub hdr_flags: Vec<String>,
    pub languages: Vec<String>,
    pub release_group: Option<String>,
    pub original_release: Option<String>,
    pub acquisition_id: Option<String>,
    pub placed_kind: String,
    pub probed_json: String,
    pub imported_at: i64,
}

/// Result of registering a movie or episode file in the catalog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileSwapOutcome {
    pub stored: CatalogFile,
    /// Superseded `CatalogFile` rows removed from the catalog whose paths may need unlinking.
    pub replaced: Vec<CatalogFile>,
    /// True when the target movie or at least one covered episode previously held a file.
    pub was_upgrade: bool,
}

/// Stored wanted/scheduler job (`wanted_jobs`). Upserted by `target_key`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WantedJob {
    pub id: i64,
    pub target_key: String,
    pub kind: WantedTargetKind,
    pub movie_id: Option<i64>,
    pub series_id: Option<i64>,
    pub season_number: Option<u32>,
    pub episode_number: Option<u32>,
    pub reason: WantedReason,
    pub state: WantedState,
    pub eligible_at: i64,
    pub last_searched_at: Option<i64>,
    pub next_search_at: i64,
    pub attempts: u32,
    pub active_acq_id: Option<String>,
    pub held_candidate_json: Option<String>,
    pub hold_until_ms: Option<i64>,
    pub last_error: Option<String>,
    pub updated_at: i64,
}

/// Stored release history row (`release_history`). `id == 0` before append.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogHistoryEntry {
    pub id: i64,
    pub kind: LibraryKind,
    pub movie_id: Option<i64>,
    pub series_id: Option<i64>,
    pub season_number: Option<u32>,
    pub episode_number: Option<u32>,
    pub event_type: HistoryEventType,
    pub release_title: String,
    pub quality_name: Option<String>,
    pub score: Option<i32>,
    pub source_id: Option<String>,
    pub dedupe_key: Option<String>,
    pub info_hash: Option<String>,
    pub acquisition_id: Option<String>,
    pub file_path: Option<String>,
    pub message: Option<String>,
    pub created_at: i64,
}

/// Stored blocklist row (`blocklist`). `id == 0` before add.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogBlocklistEntry {
    pub id: i64,
    pub kind: LibraryKind,
    pub movie_id: Option<i64>,
    pub series_id: Option<i64>,
    pub release_title: String,
    pub quality_name: Option<String>,
    pub dedupe_key: String,
    pub info_hash: Option<String>,
    pub reason: String,
    pub expires_at: Option<i64>,
    pub created_at: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct CutoffRuleView {
    #[serde(default)]
    cutoff_custom_score: Option<i32>,
}

/// Maps a canonical quality rung label (e.g. `"WEB-DL-1080p"`, `"Remux-2160p"`) to
/// the domain `quality_score` scale (`10..=180`).
pub fn quality_rung_score(label: &str) -> i32 {
    let l = label.trim().to_ascii_lowercase();
    let (r4k, r1080, r720) = (
        l.contains("2160") || l.contains("4k"),
        l.contains("1080"),
        l.contains("720"),
    );
    let bd = l.contains("bluray") || l.contains("bdrip");
    match () {
        () if l.contains("remux") && r4k => 180,
        () if bd && r4k => 170,
        () if (l.contains("web") || l.contains("uhd")) && r4k => 160,
        () if l.contains("hdtv") && r4k => 150,
        () if l.contains("remux") && r1080 => 140,
        () if bd && r1080 => 130,
        () if l.contains("web") && r1080 => 120,
        () if bd && r720 => 110,
        () if l.contains("web") && r720 => 100,
        () if l.contains("hdtv") && r1080 => 80,
        () if l.contains("hdtv") && r720 => 70,
        () if l.contains("dvd") => 40,
        () if l.contains("sdtv") || l.contains("sd") => 20,
        () if l == "ts" || l.contains("telesync") => 15,
        () if l == "cam" => 10,
        () => 120,
    }
}

pub const SYNTHETIC_EXTERNAL_ID_MIN: u32 = 1_900_000_000;
pub const SYNTHETIC_EXTERNAL_ID_MAX: u32 = 2_100_000_000;

/// Filters out zero or synthetic disk-scan external IDs (`1_900_000_000..2_100_000_000`).
pub fn real_external_id(id: Option<u32>) -> Option<u32> {
    id.filter(|&n| n > 0 && !(SYNTHETIC_EXTERNAL_ID_MIN..SYNTHETIC_EXTERNAL_ID_MAX).contains(&n))
}

/// Evaluates whether a file's `(quality_score, custom_format_score)` satisfies `profile`.
pub fn is_cutoff_met(
    profile: &CatalogQualityProfile,
    quality_score: i32,
    custom_score: i32,
) -> bool {
    if !profile.upgrade_allowed {
        return true;
    }
    if quality_score < quality_rung_score(&profile.cutoff_quality) {
        return false;
    }
    let rule: CutoffRuleView = serde_json::from_str(&profile.rules_json).unwrap_or_default();
    rule.cutoff_custom_score
        .is_none_or(|min_cf| custom_score >= min_cf)
}

/// Persistence port for the Embedded Lite \*arr catalog (`0006_embedded_arr.sql`).
#[async_trait]
pub trait EmbeddedCatalogStore: Send + Sync {
    async fn list_root_folders(
        &self,
        kind: LibraryKind,
    ) -> Result<Vec<CatalogRootFolder>, CoreError>;
    async fn get_root_folder(&self, id: i64) -> Result<Option<CatalogRootFolder>, CoreError>;
    async fn add_root_folder(
        &self,
        kind: LibraryKind,
        path: &str,
        now_ms: i64,
    ) -> Result<CatalogRootFolder, CoreError>;
    async fn remove_root_folder(&self, id: i64) -> Result<bool, CoreError>;

    async fn list_quality_profiles(
        &self,
        kind: LibraryKind,
    ) -> Result<Vec<CatalogQualityProfile>, CoreError>;
    async fn get_quality_profile(
        &self,
        id: i64,
    ) -> Result<Option<CatalogQualityProfile>, CoreError>;
    async fn save_quality_profile(
        &self,
        profile: &CatalogQualityProfile,
        now_ms: i64,
    ) -> Result<CatalogQualityProfile, CoreError>;
    async fn delete_quality_profile(&self, id: i64) -> Result<bool, CoreError>;

    async fn list_delay_profiles(&self) -> Result<Vec<CatalogDelayProfile>, CoreError>;
    async fn save_delay_profile(
        &self,
        profile: &CatalogDelayProfile,
        now_ms: i64,
    ) -> Result<CatalogDelayProfile, CoreError>;
    async fn delete_delay_profile(&self, id: i64) -> Result<bool, CoreError>;

    async fn list_tags(&self) -> Result<Vec<CatalogTag>, CoreError>;
    async fn ensure_tag(&self, label: &str, now_ms: i64) -> Result<CatalogTag, CoreError>;
    async fn rename_tag(&self, id: i64, label: &str) -> Result<Option<CatalogTag>, CoreError>;
    async fn remove_tag(&self, id: i64) -> Result<bool, CoreError>;

    async fn list_collections(&self) -> Result<Vec<CatalogCollection>, CoreError>;
    async fn upsert_collection_by_tmdb(
        &self,
        col: &CatalogCollection,
        now_ms: i64,
    ) -> Result<CatalogCollection, CoreError>;
    /// Add authoritative TMDB members already tracked locally; preserve all settings.
    async fn attach_collection_movies(
        &self,
        collection_id: i64,
        tmdb_ids: &[u32],
        now_ms: i64,
    ) -> Result<(), CoreError>;
    async fn update_collection(
        &self,
        col: &CatalogCollection,
        now_ms: i64,
    ) -> Result<Option<CatalogCollection>, CoreError>;
    async fn bulk_touch_collections(
        &self,
        ids: &[i64],
        monitored: bool,
        now_ms: i64,
    ) -> Result<usize, CoreError>;

    async fn list_movies(&self) -> Result<Vec<CatalogMovie>, CoreError>;
    async fn get_movie(&self, id: i64) -> Result<Option<CatalogMovie>, CoreError>;
    async fn get_movie_by_tmdb(&self, tmdb_id: u32) -> Result<Option<CatalogMovie>, CoreError>;
    /// Inserts when `movie.id <= 0`, updates existing row when `movie.id > 0`.
    async fn save_movie(
        &self,
        movie: &CatalogMovie,
        now_ms: i64,
    ) -> Result<CatalogMovie, CoreError>;
    async fn delete_movie(
        &self,
        id: i64,
    ) -> Result<Option<(CatalogMovie, Vec<CatalogFile>)>, CoreError>;

    async fn list_series(&self) -> Result<Vec<CatalogSeries>, CoreError>;
    async fn get_series(&self, id: i64) -> Result<Option<CatalogSeries>, CoreError>;
    async fn get_series_by_external(
        &self,
        tvdb_id: Option<u32>,
        tmdb_id: Option<u32>,
    ) -> Result<Option<CatalogSeries>, CoreError>;
    async fn insert_series(
        &self,
        series: &CatalogSeries,
        seasons: &[CatalogSeason],
        episodes: &[CatalogEpisode],
        now_ms: i64,
    ) -> Result<CatalogSeries, CoreError>;
    async fn save_series(
        &self,
        series: &CatalogSeries,
        now_ms: i64,
    ) -> Result<Option<CatalogSeries>, CoreError>;
    async fn sync_series_episodes(
        &self,
        series_id: i64,
        seasons: &[CatalogSeason],
        episodes: &[CatalogEpisode],
        now_ms: i64,
    ) -> Result<Vec<CatalogEpisode>, CoreError>;
    async fn list_seasons(&self, series_id: i64) -> Result<Vec<CatalogSeason>, CoreError>;
    async fn list_episodes(&self, series_id: i64) -> Result<Vec<CatalogEpisode>, CoreError>;
    async fn set_season_monitored(
        &self,
        series_id: i64,
        season: u32,
        monitored: bool,
        now_ms: i64,
    ) -> Result<usize, CoreError>;
    async fn set_episodes_monitored(
        &self,
        series_id: i64,
        episodes: &[(u32, u32)],
        monitored: bool,
        now_ms: i64,
    ) -> Result<usize, CoreError>;
    async fn delete_series(
        &self,
        id: i64,
    ) -> Result<Option<(CatalogSeries, Vec<CatalogFile>)>, CoreError>;

    async fn list_files_for_movie(&self, movie_id: i64) -> Result<Vec<CatalogFile>, CoreError>;
    async fn list_files_for_series(&self, series_id: i64) -> Result<Vec<CatalogFile>, CoreError>;
    async fn get_file(&self, file_id: i64) -> Result<Option<CatalogFile>, CoreError>;
    async fn find_files_by_acquisition(
        &self,
        acquisition_id: &str,
    ) -> Result<Vec<CatalogFile>, CoreError>;
    async fn register_movie_file(
        &self,
        movie_id: i64,
        file: &CatalogFile,
        cutoff_met: bool,
        now_ms: i64,
    ) -> Result<FileSwapOutcome, CoreError>;
    async fn register_episode_file(
        &self,
        series_id: i64,
        episodes: &[(u32, u32)],
        file: &CatalogFile,
        cutoff_met: bool,
        now_ms: i64,
    ) -> Result<FileSwapOutcome, CoreError>;
    async fn update_file_path(
        &self,
        file_id: i64,
        relative_path: &str,
        absolute_path: &str,
    ) -> Result<Option<CatalogFile>, CoreError>;
    async fn set_file_cutoff_met(
        &self,
        file_id: i64,
        cutoff_met: bool,
        now_ms: i64,
    ) -> Result<(), CoreError> {
        let _ = (file_id, cutoff_met, now_ms);
        Ok(())
    }
    async fn delete_file(
        &self,
        file_id: i64,
        now_ms: i64,
    ) -> Result<Option<CatalogFile>, CoreError>;

    async fn list_wanted_jobs(
        &self,
        kind: Option<LibraryKind>,
    ) -> Result<Vec<WantedJob>, CoreError>;
    async fn get_wanted_job(&self, id: i64) -> Result<Option<WantedJob>, CoreError>;
    async fn upsert_wanted_job(&self, job: &WantedJob, now_ms: i64)
        -> Result<WantedJob, CoreError>;
    async fn remove_wanted_job_by_key(&self, target_key: &str) -> Result<bool, CoreError>;
    async fn promote_due_air_date_gates(&self, now_ms: i64) -> Result<usize, CoreError>;

    async fn list_history(
        &self,
        kind: LibraryKind,
        limit: usize,
    ) -> Result<Vec<CatalogHistoryEntry>, CoreError>;
    async fn get_history_entry(&self, id: i64) -> Result<Option<CatalogHistoryEntry>, CoreError>;
    async fn append_history(
        &self,
        entry: &CatalogHistoryEntry,
        now_ms: i64,
    ) -> Result<CatalogHistoryEntry, CoreError>;

    async fn list_blocklist(
        &self,
        kind: LibraryKind,
    ) -> Result<Vec<CatalogBlocklistEntry>, CoreError>;
    async fn add_blocklist(
        &self,
        entry: &CatalogBlocklistEntry,
        now_ms: i64,
    ) -> Result<CatalogBlocklistEntry, CoreError>;
    async fn remove_blocklist(&self, kind: LibraryKind, id: i64) -> Result<bool, CoreError>;
    async fn clear_blocklist(&self, kind: LibraryKind) -> Result<usize, CoreError>;
    async fn is_blocklisted(
        &self,
        dedupe_key: Option<&str>,
        info_hash: Option<&str>,
        now_ms: i64,
    ) -> Result<bool, CoreError>;
}

pub use super::store_port_fake::FakeEmbeddedCatalogStore;
