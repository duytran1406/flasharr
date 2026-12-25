//! Repository port, domain catalog records, and in-memory fake for Embedded Lite \*arr.
//!
//! Pure Rust with zero database or network dependencies (`ADR 0008` / `ADR 0019`).
//! `flasharr-store` implements [`EmbeddedCatalogStore`] against `0006_embedded_arr.sql`,
//! while unit tests run directly against [`FakeEmbeddedCatalogStore`].

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    sync::Mutex,
};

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

// ===========================================================================
// In-Memory FakeEmbeddedCatalogStore
// ===========================================================================

#[derive(Default)]
struct FakeStoreState {
    next_id: i64,
    root_folders: BTreeMap<i64, CatalogRootFolder>,
    quality_profiles: BTreeMap<i64, CatalogQualityProfile>,
    delay_profiles: BTreeMap<i64, CatalogDelayProfile>,
    tags: BTreeMap<i64, CatalogTag>,
    collections: BTreeMap<i64, CatalogCollection>,
    movies: BTreeMap<i64, CatalogMovie>,
    series: BTreeMap<i64, CatalogSeries>,
    seasons: BTreeMap<(i64, u32), CatalogSeason>,
    episodes: BTreeMap<i64, CatalogEpisode>,
    files: BTreeMap<i64, CatalogFile>,
    wanted_jobs: BTreeMap<i64, WantedJob>,
    history: BTreeMap<i64, CatalogHistoryEntry>,
    blocklist: BTreeMap<i64, CatalogBlocklistEntry>,
}

impl FakeStoreState {
    fn alloc_id(&mut self) -> i64 {
        self.next_id += 1;
        self.next_id
    }

    fn recompute_series_rollups(&mut self, series_id: i64, now_ms: i64) {
        let season_count = self
            .seasons
            .keys()
            .filter(|(sid, snum)| *sid == series_id && *snum > 0)
            .count() as u32;
        let (mut total_eps, mut file_eps, mut coverage_eps) = (0u32, 0u32, 0u32);
        for ep in self.episodes.values() {
            if ep.series_id == series_id && ep.season_number > 0 {
                total_eps += 1;
                file_eps += u32::from(ep.has_file);
                coverage_eps +=
                    u32::from(ep.has_file || ep.air_date_ms.is_none_or(|date| date <= now_ms));
            }
        }
        let size_on_disk: i64 = self
            .files
            .values()
            .filter(|f| f.series_id == Some(series_id))
            .map(|f| f.size_bytes)
            .sum();
        if let Some(s) = self.series.get_mut(&series_id) {
            s.season_count = season_count;
            s.total_episode_count = total_eps;
            s.episode_file_count = file_eps;
            s.coverage_episode_count = coverage_eps;
            s.coverage_file_count = file_eps;
            s.size_on_disk = size_on_disk;
        }
    }

    fn recompute_collection_movies(&self, col: &CatalogCollection) -> CatalogCollection {
        let mut updated = col.clone();
        updated.movie_ids = self
            .movies
            .values()
            .filter(|m| m.collection_id == Some(col.id))
            .map(|m| m.id)
            .collect();
        updated
    }
}

/// In-memory [`EmbeddedCatalogStore`] enforcing foreign-key & in-use constraints.
pub struct FakeEmbeddedCatalogStore {
    inner: Mutex<FakeStoreState>,
}

impl Default for FakeEmbeddedCatalogStore {
    fn default() -> Self {
        Self::with_seeded_defaults()
    }
}

impl FakeEmbeddedCatalogStore {
    pub fn empty() -> Self {
        Self {
            inner: Mutex::new(FakeStoreState::default()),
        }
    }

    pub fn with_seeded_defaults() -> Self {
        let mut st = FakeStoreState::default();
        seed_default_profiles(&mut st);
        Self {
            inner: Mutex::new(st),
        }
    }

    fn with_lock<T, F>(&self, f: F) -> Result<T, CoreError>
    where
        F: FnOnce(&mut FakeStoreState) -> Result<T, CoreError>,
    {
        let mut guard = self
            .inner
            .lock()
            .map_err(|_| CoreError::permanent("Catalog store lock poisoned."))?;
        f(&mut guard)
    }
}

fn seed_default_profiles(st: &mut FakeStoreState) {
    let i1080 = "SDTV,DVD,HDTV-720p,WEBRip-720p,WEB-DL-720p,BluRay-720p,HDTV-1080p,WEBRip-1080p,WEB-DL-1080p,BluRay-1080p,Remux-1080p";
    let i4k = "WEBRip-1080p,WEB-DL-1080p,BluRay-1080p,Remux-1080p,HDTV-2160p,WEBRip-2160p,WEB-DL-2160p,BluRay-2160p,Remux-2160p";
    let ivi = "SDTV,DVD,HDTV-720p,WEBRip-720p,WEB-DL-720p,BluRay-720p,HDTV-1080p,WEBRip-1080p,WEB-DL-1080p,BluRay-1080p,Remux-1080p,WEBRip-2160p,WEB-DL-2160p,BluRay-2160p,Remux-2160p";
    let vi_rules =
        r#"{"cutoff_custom_score":80,"viet_dub":100,"viet_sub":80,"dolby_vision":50,"hdr":30}"#;

    for (name, cutoff, csv, rules, is_default) in [
        ("Standard 1080p", "WEB-DL-1080p", i1080, "{}", true),
        ("Ultra-HD 4K", "WEB-DL-2160p", i4k, "{}", false),
        (
            "Vietnamese VIP Preferred",
            "WEB-DL-1080p",
            ivi,
            vi_rules,
            false,
        ),
    ] {
        let id = st.alloc_id();
        st.quality_profiles.insert(
            id,
            CatalogQualityProfile {
                id,
                name: name.to_owned(),
                cutoff_quality: cutoff.to_owned(),
                upgrade_allowed: true,
                items: csv.split(',').map(str::to_owned).collect(),
                rules_json: rules.to_owned(),
                is_default,
                ..CatalogQualityProfile::default()
            },
        );
    }
    let dp_id = st.alloc_id();
    st.delay_profiles.insert(
        dp_id,
        CatalogDelayProfile {
            id: dp_id,
            name: "Fshare & Debrid Instant".to_owned(),
            preferred_protocol: "debrid_direct".to_owned(),
            ..CatalogDelayProfile::default()
        },
    );
}

#[async_trait]
impl EmbeddedCatalogStore for FakeEmbeddedCatalogStore {
    async fn list_root_folders(
        &self,
        kind: LibraryKind,
    ) -> Result<Vec<CatalogRootFolder>, CoreError> {
        self.with_lock(|st| {
            Ok(st
                .root_folders
                .values()
                .filter(|rf| rf.kind == kind)
                .cloned()
                .collect())
        })
    }

    async fn get_root_folder(&self, id: i64) -> Result<Option<CatalogRootFolder>, CoreError> {
        self.with_lock(|st| Ok(st.root_folders.get(&id).cloned()))
    }

    async fn add_root_folder(
        &self,
        kind: LibraryKind,
        path: &str,
        now_ms: i64,
    ) -> Result<CatalogRootFolder, CoreError> {
        self.with_lock(|st| {
            if st.root_folders.values().any(|rf| rf.path == path) {
                return Err(CoreError::invalid(format!(
                    "Root folder '{path}' already exists."
                )));
            }
            let id = st.alloc_id();
            let row = CatalogRootFolder {
                id,
                kind,
                path: path.to_owned(),
                created_at: now_ms,
            };
            st.root_folders.insert(id, row.clone());
            Ok(row)
        })
    }

    async fn remove_root_folder(&self, id: i64) -> Result<bool, CoreError> {
        self.with_lock(|st| {
            let used = st
                .movies
                .values()
                .filter(|m| m.root_folder_id == id)
                .count()
                + st.series
                    .values()
                    .filter(|s| s.root_folder_id == id)
                    .count();
            if used > 0 {
                return Err(CoreError::invalid(format!(
                    "Cannot delete root folder {id}: referenced by {used} library title(s)."
                )));
            }
            Ok(st.root_folders.remove(&id).is_some())
        })
    }

    async fn list_quality_profiles(
        &self,
        kind: LibraryKind,
    ) -> Result<Vec<CatalogQualityProfile>, CoreError> {
        self.with_lock(|st| {
            Ok(st
                .quality_profiles
                .values()
                .filter(|p| p.kind.is_none() || p.kind == Some(kind))
                .cloned()
                .collect())
        })
    }

    async fn get_quality_profile(
        &self,
        id: i64,
    ) -> Result<Option<CatalogQualityProfile>, CoreError> {
        self.with_lock(|st| Ok(st.quality_profiles.get(&id).cloned()))
    }

    async fn save_quality_profile(
        &self,
        profile: &CatalogQualityProfile,
        now_ms: i64,
    ) -> Result<CatalogQualityProfile, CoreError> {
        self.with_lock(|st| {
            if st
                .quality_profiles
                .values()
                .any(|p| p.id != profile.id && p.name.eq_ignore_ascii_case(&profile.name))
            {
                return Err(CoreError::invalid(format!(
                    "A quality profile named '{}' already exists.",
                    profile.name
                )));
            }
            if profile.id > 0 {
                if let Some(existing) = st.quality_profiles.get_mut(&profile.id) {
                    existing.name.clone_from(&profile.name);
                    existing.cutoff_quality.clone_from(&profile.cutoff_quality);
                    existing.upgrade_allowed = profile.upgrade_allowed;
                    existing.items.clone_from(&profile.items);
                    if !profile.rules_json.is_empty() {
                        existing.rules_json.clone_from(&profile.rules_json);
                    }
                    existing.is_default = profile.is_default;
                    existing.updated_at = now_ms;
                    return Ok(existing.clone());
                }
            }
            let id = if profile.id > 0 {
                st.next_id = st.next_id.max(profile.id);
                profile.id
            } else {
                st.alloc_id()
            };
            let mut row = profile.clone();
            row.id = id;
            if row.rules_json.is_empty() {
                row.rules_json = "{}".to_owned();
            }
            row.created_at = now_ms;
            row.updated_at = now_ms;
            st.quality_profiles.insert(id, row.clone());
            Ok(row)
        })
    }

    async fn delete_quality_profile(&self, id: i64) -> Result<bool, CoreError> {
        self.with_lock(|st| {
            let in_use = st
                .movies
                .values()
                .filter(|m| m.quality_profile_id == id)
                .count()
                + st.series
                    .values()
                    .filter(|s| s.quality_profile_id == id)
                    .count();
            if in_use > 0 {
                return Err(CoreError::invalid(format!(
                    "Cannot delete quality profile {id}: it is currently in use by {in_use} library title(s)."
                )));
            }
            Ok(st.quality_profiles.remove(&id).is_some())
        })
    }

    async fn list_delay_profiles(&self) -> Result<Vec<CatalogDelayProfile>, CoreError> {
        self.with_lock(|st| Ok(st.delay_profiles.values().cloned().collect()))
    }

    async fn save_delay_profile(
        &self,
        profile: &CatalogDelayProfile,
        now_ms: i64,
    ) -> Result<CatalogDelayProfile, CoreError> {
        self.with_lock(|st| {
            if profile.id > 0 {
                if let Some(existing) = st.delay_profiles.get_mut(&profile.id) {
                    existing.name.clone_from(&profile.name);
                    existing
                        .preferred_protocol
                        .clone_from(&profile.preferred_protocol);
                    existing.delay_seconds = profile.delay_seconds;
                    existing.updated_at = now_ms;
                    return Ok(existing.clone());
                }
            }
            let id = if profile.id > 0 {
                st.next_id = st.next_id.max(profile.id);
                profile.id
            } else {
                st.alloc_id()
            };
            let mut row = profile.clone();
            row.id = id;
            row.created_at = now_ms;
            row.updated_at = now_ms;
            st.delay_profiles.insert(id, row.clone());
            Ok(row)
        })
    }

    async fn delete_delay_profile(&self, id: i64) -> Result<bool, CoreError> {
        self.with_lock(|st| {
            for m in st
                .movies
                .values_mut()
                .filter(|m| m.delay_profile_id == Some(id))
            {
                m.delay_profile_id = None;
            }
            for s in st
                .series
                .values_mut()
                .filter(|s| s.delay_profile_id == Some(id))
            {
                s.delay_profile_id = None;
            }
            Ok(st.delay_profiles.remove(&id).is_some())
        })
    }

    async fn list_tags(&self) -> Result<Vec<CatalogTag>, CoreError> {
        self.with_lock(|st| Ok(st.tags.values().cloned().collect()))
    }

    async fn ensure_tag(&self, label: &str, now_ms: i64) -> Result<CatalogTag, CoreError> {
        self.with_lock(|st| {
            if let Some(found) = st
                .tags
                .values()
                .find(|t| t.label.eq_ignore_ascii_case(label))
            {
                return Ok(found.clone());
            }
            let id = st.alloc_id();
            let row = CatalogTag {
                id,
                label: label.to_owned(),
                created_at: now_ms,
            };
            st.tags.insert(id, row.clone());
            Ok(row)
        })
    }

    async fn rename_tag(&self, id: i64, label: &str) -> Result<Option<CatalogTag>, CoreError> {
        self.with_lock(|st| {
            if st
                .tags
                .values()
                .any(|t| t.id != id && t.label.eq_ignore_ascii_case(label))
            {
                return Err(CoreError::invalid(format!("Tag '{label}' already exists.")));
            }
            let Some(existing) = st.tags.get_mut(&id) else {
                return Ok(None);
            };
            let old = std::mem::replace(&mut existing.label, label.to_owned());
            let updated = existing.clone();
            for tags in st
                .movies
                .values_mut()
                .map(|m| &mut m.tags)
                .chain(st.series.values_mut().map(|s| &mut s.tags))
            {
                for t in tags.iter_mut().filter(|t| t.eq_ignore_ascii_case(&old)) {
                    *t = label.to_owned();
                }
            }
            Ok(Some(updated))
        })
    }

    async fn remove_tag(&self, id: i64) -> Result<bool, CoreError> {
        self.with_lock(|st| {
            let Some(removed) = st.tags.remove(&id) else {
                return Ok(false);
            };
            for tags in st
                .movies
                .values_mut()
                .map(|m| &mut m.tags)
                .chain(st.series.values_mut().map(|s| &mut s.tags))
            {
                tags.retain(|t| !t.eq_ignore_ascii_case(&removed.label));
            }
            Ok(true)
        })
    }

    async fn list_collections(&self) -> Result<Vec<CatalogCollection>, CoreError> {
        self.with_lock(|st| {
            Ok(st
                .collections
                .values()
                .map(|c| st.recompute_collection_movies(c))
                .collect())
        })
    }

    async fn upsert_collection_by_tmdb(
        &self,
        col: &CatalogCollection,
        now_ms: i64,
    ) -> Result<CatalogCollection, CoreError> {
        self.with_lock(|st| {
            if let Some(existing) = st
                .collections
                .values_mut()
                .find(|c| c.tmdb_id == col.tmdb_id)
            {
                existing.title.clone_from(&col.title);
                if col.overview.is_some() {
                    existing.overview.clone_from(&col.overview);
                }
                if col.poster.is_some() {
                    existing.poster.clone_from(&col.poster);
                }
                existing.updated_at = now_ms;
                let snap = existing.clone();
                return Ok(st.recompute_collection_movies(&snap));
            }
            let id = st.alloc_id();
            let mut row = col.clone();
            row.id = id;
            row.movie_ids.clear();
            row.updated_at = now_ms;
            st.collections.insert(id, row.clone());
            Ok(row)
        })
    }

    async fn attach_collection_movies(
        &self,
        collection_id: i64,
        tmdb_ids: &[u32],
        now_ms: i64,
    ) -> Result<(), CoreError> {
        self.with_lock(|st| {
            if !st.collections.contains_key(&collection_id) {
                return Err(CoreError::not_found("collection"));
            }
            for movie in st.movies.values_mut() {
                if movie.tmdb_id > 0 && tmdb_ids.contains(&movie.tmdb_id) {
                    movie.collection_id = Some(collection_id);
                    movie.updated_at = now_ms;
                }
            }
            Ok(())
        })
    }

    async fn update_collection(
        &self,
        col: &CatalogCollection,
        now_ms: i64,
    ) -> Result<Option<CatalogCollection>, CoreError> {
        self.with_lock(|st| {
            let Some(existing) = st.collections.get_mut(&col.id) else {
                return Ok(None);
            };
            existing.title.clone_from(&col.title);
            existing.tmdb_id = col.tmdb_id;
            existing.monitored = col.monitored;
            existing.root_folder_id = col.root_folder_id;
            existing.quality_profile_id = col.quality_profile_id;
            existing.updated_at = now_ms;
            let snap = existing.clone();
            let wanted: HashSet<i64> = col.movie_ids.iter().copied().collect();
            for m in st.movies.values_mut() {
                if wanted.contains(&m.id) {
                    m.collection_id = Some(col.id);
                } else if m.collection_id == Some(col.id) && !col.movie_ids.is_empty() {
                    m.collection_id = None;
                }
            }
            Ok(Some(st.recompute_collection_movies(&snap)))
        })
    }

    async fn bulk_touch_collections(
        &self,
        ids: &[i64],
        monitored: bool,
        now_ms: i64,
    ) -> Result<usize, CoreError> {
        self.with_lock(|st| {
            let mut count = 0usize;
            for id in ids {
                if let Some(col) = st.collections.get_mut(id) {
                    col.monitored = monitored;
                    col.updated_at = now_ms;
                    count += 1;
                }
            }
            Ok(count)
        })
    }

    async fn list_movies(&self) -> Result<Vec<CatalogMovie>, CoreError> {
        self.with_lock(|st| Ok(st.movies.values().cloned().collect()))
    }

    async fn get_movie(&self, id: i64) -> Result<Option<CatalogMovie>, CoreError> {
        self.with_lock(|st| Ok(st.movies.get(&id).cloned()))
    }

    async fn get_movie_by_tmdb(&self, tmdb_id: u32) -> Result<Option<CatalogMovie>, CoreError> {
        self.with_lock(|st| Ok(st.movies.values().find(|m| m.tmdb_id == tmdb_id).cloned()))
    }

    async fn save_movie(
        &self,
        movie: &CatalogMovie,
        now_ms: i64,
    ) -> Result<CatalogMovie, CoreError> {
        self.with_lock(|st| {
            if movie.id > 0 {
                let Some(existing) = st.movies.get(&movie.id) else {
                    return Err(CoreError::not_found("Movie not found."));
                };
                let mut updated = movie.clone();
                updated.created_at = existing.created_at;
                updated.has_file = existing.has_file;
                updated.size_on_disk = existing.size_on_disk;
                updated.updated_at = now_ms;
                st.movies.insert(movie.id, updated.clone());
                return Ok(updated);
            }
            if st.movies.values().any(|m| m.tmdb_id == movie.tmdb_id) {
                return Err(CoreError::invalid(format!(
                    "Movie with TMDB id {} is already in the library.",
                    movie.tmdb_id
                )));
            }
            let id = st.alloc_id();
            let mut row = movie.clone();
            row.id = id;
            row.refreshed_at = Some(now_ms);
            row.created_at = now_ms;
            row.updated_at = now_ms;
            st.movies.insert(id, row.clone());
            Ok(row)
        })
    }

    async fn delete_movie(
        &self,
        id: i64,
    ) -> Result<Option<(CatalogMovie, Vec<CatalogFile>)>, CoreError> {
        self.with_lock(|st| {
            let Some(removed) = st.movies.remove(&id) else {
                return Ok(None);
            };
            let fids: Vec<i64> = st
                .files
                .values()
                .filter(|f| f.movie_id == Some(id))
                .map(|f| f.id)
                .collect();
            let files = fids
                .into_iter()
                .filter_map(|fid| st.files.remove(&fid))
                .collect();
            st.wanted_jobs.retain(|_, j| j.movie_id != Some(id));
            st.blocklist.retain(|_, b| b.movie_id != Some(id));
            Ok(Some((removed, files)))
        })
    }

    async fn list_series(&self) -> Result<Vec<CatalogSeries>, CoreError> {
        self.with_lock(|st| Ok(st.series.values().cloned().collect()))
    }

    async fn get_series(&self, id: i64) -> Result<Option<CatalogSeries>, CoreError> {
        self.with_lock(|st| Ok(st.series.get(&id).cloned()))
    }

    async fn get_series_by_external(
        &self,
        tvdb_id: Option<u32>,
        tmdb_id: Option<u32>,
    ) -> Result<Option<CatalogSeries>, CoreError> {
        self.with_lock(|st| {
            if let Some(tvdb) = tvdb_id {
                if let Some(found) = st.series.values().find(|s| s.tvdb_id == tvdb) {
                    return Ok(Some(found.clone()));
                }
            }
            if let Some(tmdb) = tmdb_id {
                if let Some(found) = st.series.values().find(|s| s.tmdb_id == Some(tmdb)) {
                    return Ok(Some(found.clone()));
                }
            }
            Ok(None)
        })
    }

    async fn insert_series(
        &self,
        series: &CatalogSeries,
        seasons: &[CatalogSeason],
        episodes: &[CatalogEpisode],
        now_ms: i64,
    ) -> Result<CatalogSeries, CoreError> {
        self.with_lock(|st| {
            if st.series.values().any(|s| s.tvdb_id == series.tvdb_id) {
                return Err(CoreError::invalid(format!(
                    "Series with TVDB id {} is already in the library.",
                    series.tvdb_id
                )));
            }
            let id = st.alloc_id();
            let mut row = series.clone();
            row.id = id;
            row.refreshed_at = Some(now_ms);
            row.created_at = now_ms;
            row.updated_at = now_ms;
            st.series.insert(id, row);
            upsert_seasons_and_episodes(st, id, seasons, episodes, now_ms);
            st.recompute_series_rollups(id, now_ms);
            st.series
                .get(&id)
                .cloned()
                .ok_or_else(|| CoreError::permanent("Inserted series missing from store."))
        })
    }

    async fn save_series(
        &self,
        series: &CatalogSeries,
        now_ms: i64,
    ) -> Result<Option<CatalogSeries>, CoreError> {
        self.with_lock(|st| {
            let Some(existing) = st.series.get(&series.id) else {
                return Ok(None);
            };
            let mut updated = series.clone();
            updated.created_at = existing.created_at;
            updated.updated_at = now_ms;
            st.series.insert(series.id, updated);
            st.recompute_series_rollups(series.id, now_ms);
            Ok(st.series.get(&series.id).cloned())
        })
    }

    async fn sync_series_episodes(
        &self,
        series_id: i64,
        seasons: &[CatalogSeason],
        episodes: &[CatalogEpisode],
        now_ms: i64,
    ) -> Result<Vec<CatalogEpisode>, CoreError> {
        self.with_lock(|st| {
            if !st.series.contains_key(&series_id) {
                return Err(CoreError::not_found("Series not found."));
            }
            upsert_seasons_and_episodes(st, series_id, seasons, episodes, now_ms);
            st.recompute_series_rollups(series_id, now_ms);
            Ok(sorted_episodes_for(st, series_id))
        })
    }

    async fn list_seasons(&self, series_id: i64) -> Result<Vec<CatalogSeason>, CoreError> {
        self.with_lock(|st| {
            Ok(st
                .seasons
                .values()
                .filter(|s| s.series_id == series_id)
                .cloned()
                .collect())
        })
    }

    async fn list_episodes(&self, series_id: i64) -> Result<Vec<CatalogEpisode>, CoreError> {
        self.with_lock(|st| Ok(sorted_episodes_for(st, series_id)))
    }

    async fn set_season_monitored(
        &self,
        series_id: i64,
        season: u32,
        monitored: bool,
        now_ms: i64,
    ) -> Result<usize, CoreError> {
        self.with_lock(|st| {
            if !st.series.contains_key(&series_id) {
                return Err(CoreError::not_found("Series not found."));
            }
            st.seasons
                .entry((series_id, season))
                .and_modify(|sn| sn.monitored = monitored)
                .or_insert(CatalogSeason {
                    series_id,
                    season_number: season,
                    monitored,
                    poster: None,
                    overview: None,
                });
            let mut changed = 0usize;
            for ep in st.episodes.values_mut() {
                if ep.series_id == series_id && ep.season_number == season {
                    ep.monitored = monitored;
                    ep.updated_at = now_ms;
                    changed += 1;
                }
            }
            Ok(changed.max(1))
        })
    }

    async fn set_episodes_monitored(
        &self,
        series_id: i64,
        episodes: &[(u32, u32)],
        monitored: bool,
        now_ms: i64,
    ) -> Result<usize, CoreError> {
        self.with_lock(|st| {
            if !st.series.contains_key(&series_id) {
                return Err(CoreError::not_found("Series not found."));
            }
            let targets: HashSet<(u32, u32)> = episodes.iter().copied().collect();
            let mut changed = 0usize;
            for ep in st.episodes.values_mut() {
                if ep.series_id == series_id
                    && targets.contains(&(ep.season_number, ep.episode_number))
                {
                    ep.monitored = monitored;
                    ep.updated_at = now_ms;
                    changed += 1;
                }
            }
            Ok(changed)
        })
    }

    async fn delete_series(
        &self,
        id: i64,
    ) -> Result<Option<(CatalogSeries, Vec<CatalogFile>)>, CoreError> {
        self.with_lock(|st| {
            let Some(removed) = st.series.remove(&id) else {
                return Ok(None);
            };
            st.seasons.retain(|(sid, _), _| *sid != id);
            st.episodes.retain(|_, ep| ep.series_id != id);
            let fids: Vec<i64> = st
                .files
                .values()
                .filter(|f| f.series_id == Some(id))
                .map(|f| f.id)
                .collect();
            let files = fids
                .into_iter()
                .filter_map(|fid| st.files.remove(&fid))
                .collect();
            st.wanted_jobs.retain(|_, j| j.series_id != Some(id));
            st.blocklist.retain(|_, b| b.series_id != Some(id));
            Ok(Some((removed, files)))
        })
    }

    async fn list_files_for_movie(&self, movie_id: i64) -> Result<Vec<CatalogFile>, CoreError> {
        self.with_lock(|st| {
            Ok(st
                .files
                .values()
                .filter(|f| f.movie_id == Some(movie_id))
                .cloned()
                .collect())
        })
    }

    async fn list_files_for_series(&self, series_id: i64) -> Result<Vec<CatalogFile>, CoreError> {
        self.with_lock(|st| {
            Ok(st
                .files
                .values()
                .filter(|f| f.series_id == Some(series_id))
                .cloned()
                .collect())
        })
    }

    async fn get_file(&self, file_id: i64) -> Result<Option<CatalogFile>, CoreError> {
        self.with_lock(|st| Ok(st.files.get(&file_id).cloned()))
    }

    async fn find_files_by_acquisition(
        &self,
        acquisition_id: &str,
    ) -> Result<Vec<CatalogFile>, CoreError> {
        self.with_lock(|st| {
            Ok(st
                .files
                .values()
                .filter(|f| f.acquisition_id.as_deref() == Some(acquisition_id))
                .cloned()
                .collect())
        })
    }

    async fn register_movie_file(
        &self,
        movie_id: i64,
        file: &CatalogFile,
        cutoff_met: bool,
        now_ms: i64,
    ) -> Result<FileSwapOutcome, CoreError> {
        self.with_lock(|st| swap_movie_file_in_state(st, movie_id, file, cutoff_met, now_ms))
    }

    async fn register_episode_file(
        &self,
        series_id: i64,
        episodes: &[(u32, u32)],
        file: &CatalogFile,
        cutoff_met: bool,
        now_ms: i64,
    ) -> Result<FileSwapOutcome, CoreError> {
        self.with_lock(|st| {
            swap_episode_file_in_state(st, series_id, episodes, file, cutoff_met, now_ms)
        })
    }

    async fn update_file_path(
        &self,
        file_id: i64,
        relative_path: &str,
        absolute_path: &str,
    ) -> Result<Option<CatalogFile>, CoreError> {
        self.with_lock(|st| {
            let Some(f) = st.files.get_mut(&file_id) else {
                return Ok(None);
            };
            f.relative_path = relative_path.to_owned();
            f.absolute_path = absolute_path.to_owned();
            Ok(Some(f.clone()))
        })
    }

    async fn set_file_cutoff_met(
        &self,
        file_id: i64,
        cutoff_met: bool,
        now_ms: i64,
    ) -> Result<(), CoreError> {
        self.with_lock(|st| {
            let movie_id = st.files.get(&file_id).and_then(|f| f.movie_id);
            if let Some(m) = movie_id.and_then(|mid| st.movies.get_mut(&mid)) {
                m.cutoff_met = cutoff_met;
                m.updated_at = now_ms;
            }
            for ep in st.episodes.values_mut() {
                if ep.file_id == Some(file_id) {
                    ep.cutoff_met = cutoff_met;
                    ep.updated_at = now_ms;
                }
            }
            Ok(())
        })
    }

    async fn delete_file(
        &self,
        file_id: i64,
        now_ms: i64,
    ) -> Result<Option<CatalogFile>, CoreError> {
        self.with_lock(|st| remove_file_from_state(st, file_id, now_ms))
    }

    async fn list_wanted_jobs(
        &self,
        kind: Option<LibraryKind>,
    ) -> Result<Vec<WantedJob>, CoreError> {
        self.with_lock(|st| {
            Ok(st
                .wanted_jobs
                .values()
                .filter(|j| match kind {
                    None => true,
                    Some(LibraryKind::Radarr) => j.kind == WantedTargetKind::Movie,
                    Some(LibraryKind::Sonarr) => j.kind != WantedTargetKind::Movie,
                })
                .cloned()
                .collect())
        })
    }

    async fn get_wanted_job(&self, id: i64) -> Result<Option<WantedJob>, CoreError> {
        self.with_lock(|st| Ok(st.wanted_jobs.get(&id).cloned()))
    }

    async fn upsert_wanted_job(
        &self,
        job: &WantedJob,
        now_ms: i64,
    ) -> Result<WantedJob, CoreError> {
        self.with_lock(|st| Ok(upsert_wanted_in_state(st, job, now_ms)))
    }

    async fn remove_wanted_job_by_key(&self, target_key: &str) -> Result<bool, CoreError> {
        self.with_lock(|st| {
            let before = st.wanted_jobs.len();
            st.wanted_jobs.retain(|_, j| j.target_key != target_key);
            Ok(st.wanted_jobs.len() < before)
        })
    }

    async fn promote_due_air_date_gates(&self, now_ms: i64) -> Result<usize, CoreError> {
        self.with_lock(|st| {
            let mut promoted = 0usize;
            for job in st.wanted_jobs.values_mut() {
                if job.state == WantedState::WaitingAirDate && job.eligible_at <= now_ms {
                    job.state = WantedState::Wanted;
                    job.next_search_at = now_ms;
                    job.updated_at = now_ms;
                    promoted += 1;
                }
            }
            Ok(promoted)
        })
    }

    async fn list_history(
        &self,
        kind: LibraryKind,
        limit: usize,
    ) -> Result<Vec<CatalogHistoryEntry>, CoreError> {
        self.with_lock(|st| {
            let mut rows: Vec<CatalogHistoryEntry> = st
                .history
                .values()
                .filter(|h| h.kind == kind)
                .cloned()
                .collect();
            rows.sort_by(|a, b| {
                b.created_at
                    .cmp(&a.created_at)
                    .then_with(|| b.id.cmp(&a.id))
            });
            rows.truncate(limit);
            Ok(rows)
        })
    }

    async fn get_history_entry(&self, id: i64) -> Result<Option<CatalogHistoryEntry>, CoreError> {
        self.with_lock(|st| Ok(st.history.get(&id).cloned()))
    }

    async fn append_history(
        &self,
        entry: &CatalogHistoryEntry,
        now_ms: i64,
    ) -> Result<CatalogHistoryEntry, CoreError> {
        self.with_lock(|st| {
            let id = st.alloc_id();
            let mut row = entry.clone();
            row.id = id;
            row.created_at = now_ms;
            st.history.insert(id, row.clone());
            Ok(row)
        })
    }

    async fn list_blocklist(
        &self,
        kind: LibraryKind,
    ) -> Result<Vec<CatalogBlocklistEntry>, CoreError> {
        self.with_lock(|st| {
            let mut rows: Vec<CatalogBlocklistEntry> = st
                .blocklist
                .values()
                .filter(|b| b.kind == kind)
                .cloned()
                .collect();
            rows.sort_by(|a, b| {
                b.created_at
                    .cmp(&a.created_at)
                    .then_with(|| b.id.cmp(&a.id))
            });
            Ok(rows)
        })
    }

    async fn add_blocklist(
        &self,
        entry: &CatalogBlocklistEntry,
        now_ms: i64,
    ) -> Result<CatalogBlocklistEntry, CoreError> {
        self.with_lock(|st| {
            let id = st.alloc_id();
            let mut row = entry.clone();
            row.id = id;
            row.created_at = now_ms;
            st.blocklist.insert(id, row.clone());
            Ok(row)
        })
    }

    async fn remove_blocklist(&self, kind: LibraryKind, id: i64) -> Result<bool, CoreError> {
        self.with_lock(|st| {
            if !st.blocklist.get(&id).is_some_and(|b| b.kind == kind) {
                return Ok(false);
            }
            Ok(st.blocklist.remove(&id).is_some())
        })
    }

    async fn clear_blocklist(&self, kind: LibraryKind) -> Result<usize, CoreError> {
        self.with_lock(|st| {
            let before = st.blocklist.len();
            st.blocklist.retain(|_, b| b.kind != kind);
            Ok(before - st.blocklist.len())
        })
    }

    async fn is_blocklisted(
        &self,
        dedupe_key: Option<&str>,
        info_hash: Option<&str>,
        now_ms: i64,
    ) -> Result<bool, CoreError> {
        self.with_lock(|st| {
            Ok(st.blocklist.values().any(|b| {
                if b.expires_at.is_some_and(|exp| exp <= now_ms) {
                    return false;
                }
                let key_hit = dedupe_key.is_some_and(|k| b.dedupe_key == k);
                let hash_hit = match (info_hash, b.info_hash.as_deref()) {
                    (Some(a), Some(eh)) => a.eq_ignore_ascii_case(eh),
                    _ => false,
                };
                key_hit || hash_hit
            }))
        })
    }
}

fn upsert_seasons_and_episodes(
    st: &mut FakeStoreState,
    series_id: i64,
    seasons: &[CatalogSeason],
    episodes: &[CatalogEpisode],
    now_ms: i64,
) {
    for sn in seasons {
        st.seasons
            .entry((series_id, sn.season_number))
            .and_modify(|existing| {
                if sn.poster.is_some() {
                    existing.poster.clone_from(&sn.poster);
                }
                if sn.overview.is_some() {
                    existing.overview.clone_from(&sn.overview);
                }
            })
            .or_insert_with(|| CatalogSeason {
                series_id,
                ..sn.clone()
            });
    }
    upsert_episodes_in_state(st, series_id, episodes, now_ms);
}

fn upsert_episodes_in_state(
    st: &mut FakeStoreState,
    series_id: i64,
    episodes: &[CatalogEpisode],
    now_ms: i64,
) {
    let existing_by_num: HashMap<(u32, u32), i64> = st
        .episodes
        .values()
        .filter(|ep| ep.series_id == series_id)
        .map(|ep| ((ep.season_number, ep.episode_number), ep.id))
        .collect();

    for ep in episodes {
        st.seasons
            .entry((series_id, ep.season_number))
            .or_insert(CatalogSeason {
                series_id,
                season_number: ep.season_number,
                monitored: ep.monitored,
                poster: None,
                overview: None,
            });
        if let Some(&ep_id) = existing_by_num.get(&(ep.season_number, ep.episode_number)) {
            if let Some(existing) = st.episodes.get_mut(&ep_id) {
                if !ep.title.is_empty() {
                    existing.title.clone_from(&ep.title);
                }
                if ep.overview.is_some() {
                    existing.overview.clone_from(&ep.overview);
                }
                if ep.air_date_ms.is_some() {
                    existing.air_date_ms = ep.air_date_ms;
                }
                if ep.air_date_utc.is_some() {
                    existing.air_date_utc.clone_from(&ep.air_date_utc);
                }
                existing.updated_at = now_ms;
            }
        } else {
            let id = st.alloc_id();
            let mut row = ep.clone();
            row.id = id;
            row.series_id = series_id;
            row.updated_at = now_ms;
            st.episodes.insert(id, row);
        }
    }
}

fn sorted_episodes_for(st: &FakeStoreState, series_id: i64) -> Vec<CatalogEpisode> {
    let mut eps: Vec<CatalogEpisode> = st
        .episodes
        .values()
        .filter(|ep| ep.series_id == series_id)
        .cloned()
        .collect();
    eps.sort_by_key(|ep| (ep.season_number, ep.episode_number));
    eps
}

fn swap_movie_file_in_state(
    st: &mut FakeStoreState,
    movie_id: i64,
    file: &CatalogFile,
    cutoff_met: bool,
    now_ms: i64,
) -> Result<FileSwapOutcome, CoreError> {
    if !st.movies.contains_key(&movie_id) {
        return Err(CoreError::not_found("Movie not found."));
    }
    let old_ids: Vec<i64> = st
        .files
        .values()
        .filter(|f| f.movie_id == Some(movie_id))
        .map(|f| f.id)
        .collect();
    let was_upgrade = !old_ids.is_empty();
    let replaced: Vec<CatalogFile> = old_ids
        .into_iter()
        .filter_map(|fid| st.files.remove(&fid))
        .collect();

    let new_id = st.alloc_id();
    let mut stored = file.clone();
    stored.id = new_id;
    stored.kind = CatalogMediaKind::Movie;
    stored.movie_id = Some(movie_id);
    stored.series_id = None;
    stored.imported_at = now_ms;
    st.files.insert(new_id, stored.clone());

    if let Some(movie) = st.movies.get_mut(&movie_id) {
        movie.has_file = true;
        movie.cutoff_met = cutoff_met;
        movie.size_on_disk = file.size_bytes;
        movie.updated_at = now_ms;
    }
    Ok(FileSwapOutcome {
        stored,
        replaced,
        was_upgrade,
    })
}

fn swap_episode_file_in_state(
    st: &mut FakeStoreState,
    series_id: i64,
    episodes: &[(u32, u32)],
    file: &CatalogFile,
    cutoff_met: bool,
    now_ms: i64,
) -> Result<FileSwapOutcome, CoreError> {
    let Some(series_monitored) = st.series.get(&series_id).map(|s| s.monitored) else {
        return Err(CoreError::not_found("Series not found."));
    };
    if episodes.is_empty() {
        return Err(CoreError::invalid(
            "Episode file must cover at least one episode.",
        ));
    }
    ensure_target_episodes_exist(st, series_id, episodes, series_monitored, now_ms);

    let new_id = st.alloc_id();
    let mut stored = file.clone();
    stored.id = new_id;
    stored.kind = CatalogMediaKind::Episode;
    stored.movie_id = None;
    stored.series_id = Some(series_id);
    stored.imported_at = now_ms;
    st.files.insert(new_id, stored.clone());

    let target_set: HashSet<(u32, u32)> = episodes.iter().copied().collect();
    let mut displaced_ids = HashSet::new();
    let mut was_upgrade = false;
    for ep in st.episodes.values_mut() {
        if ep.series_id == series_id && target_set.contains(&(ep.season_number, ep.episode_number))
        {
            if let Some(old_fid) = ep.file_id {
                was_upgrade = true;
                displaced_ids.insert(old_fid);
            } else if ep.has_file {
                was_upgrade = true;
            }
            ep.file_id = Some(new_id);
            ep.has_file = true;
            ep.cutoff_met = cutoff_met;
            ep.updated_at = now_ms;
        }
    }

    let still_referenced: HashSet<i64> = st
        .episodes
        .values()
        .filter(|ep| ep.series_id == series_id)
        .filter_map(|ep| ep.file_id)
        .collect();
    let replaced: Vec<CatalogFile> = displaced_ids
        .into_iter()
        .filter(|fid| !still_referenced.contains(fid))
        .filter_map(|fid| st.files.remove(&fid))
        .collect();

    st.recompute_series_rollups(series_id, now_ms);
    Ok(FileSwapOutcome {
        stored,
        replaced,
        was_upgrade,
    })
}

fn ensure_target_episodes_exist(
    st: &mut FakeStoreState,
    series_id: i64,
    episodes: &[(u32, u32)],
    default_monitored: bool,
    now_ms: i64,
) {
    let existing: HashSet<(u32, u32)> = st
        .episodes
        .values()
        .filter(|ep| ep.series_id == series_id)
        .map(|ep| (ep.season_number, ep.episode_number))
        .collect();
    for &(season, episode) in episodes {
        st.seasons
            .entry((series_id, season))
            .or_insert(CatalogSeason {
                series_id,
                season_number: season,
                monitored: default_monitored,
                poster: None,
                overview: None,
            });
        if !existing.contains(&(season, episode)) {
            let id = st.alloc_id();
            st.episodes.insert(
                id,
                CatalogEpisode {
                    id,
                    series_id,
                    season_number: season,
                    episode_number: episode,
                    title: format!("Episode {episode}"),
                    monitored: default_monitored,
                    updated_at: now_ms,
                    ..CatalogEpisode::default()
                },
            );
        }
    }
}

fn remove_file_from_state(
    st: &mut FakeStoreState,
    file_id: i64,
    now_ms: i64,
) -> Result<Option<CatalogFile>, CoreError> {
    let Some(removed) = st.files.remove(&file_id) else {
        return Ok(None);
    };
    if let Some(movie_id) = removed.movie_id {
        if let Some(movie) = st.movies.get_mut(&movie_id) {
            movie.has_file = false;
            movie.cutoff_met = false;
            movie.size_on_disk = 0;
            movie.updated_at = now_ms;
        }
    }
    if let Some(series_id) = removed.series_id {
        for ep in st
            .episodes
            .values_mut()
            .filter(|ep| ep.file_id == Some(file_id))
        {
            ep.file_id = None;
            ep.has_file = false;
            ep.cutoff_met = false;
            ep.updated_at = now_ms;
        }
        st.recompute_series_rollups(series_id, now_ms);
    }
    Ok(Some(removed))
}

fn upsert_wanted_in_state(st: &mut FakeStoreState, job: &WantedJob, now_ms: i64) -> WantedJob {
    if let Some(existing) = st
        .wanted_jobs
        .values_mut()
        .find(|j| j.target_key == job.target_key)
    {
        existing.reason = job.reason;
        existing.state = job.state;
        existing.eligible_at = job.eligible_at;
        existing.next_search_at = job.next_search_at;
        existing.active_acq_id.clone_from(&job.active_acq_id);
        existing
            .held_candidate_json
            .clone_from(&job.held_candidate_json);
        existing.hold_until_ms = job.hold_until_ms;
        existing.last_error.clone_from(&job.last_error);
        existing.updated_at = now_ms;
        return existing.clone();
    }
    let id = st.alloc_id();
    let mut row = job.clone();
    row.id = id;
    row.updated_at = now_ms;
    st.wanted_jobs.insert(id, row.clone());
    row
}
