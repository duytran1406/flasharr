//! Record, input, and enum types for the 15 tables of `0006_embedded_arr.sql`.

use flasharr_core::{
    domain::{CoreError, Timestamp},
    ports::LibraryKind,
};

/// Whether a catalog entity belongs to Movies (`Radarr`) or TV Series (`Sonarr`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CatalogMediaKind {
    Movie,
    Series,
}

impl CatalogMediaKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Movie => "movie",
            Self::Series => "series",
        }
    }

    pub fn parse(value: &str) -> Result<Self, CoreError> {
        match value {
            "movie" => Ok(Self::Movie),
            "series" => Ok(Self::Series),
            other => Err(CoreError::permanent(format!(
                "unknown catalog media kind: {other}"
            ))),
        }
    }

    pub fn to_library_kind(self) -> LibraryKind {
        match self {
            Self::Movie => LibraryKind::Radarr,
            Self::Series => LibraryKind::Sonarr,
        }
    }
}

impl From<LibraryKind> for CatalogMediaKind {
    fn from(kind: LibraryKind) -> Self {
        match kind {
            LibraryKind::Radarr => Self::Movie,
            LibraryKind::Sonarr => Self::Series,
        }
    }
}

/// Scope of a quality profile (`'movie'`, `'series'`, or `'any'`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ProfileKind {
    Movie,
    Series,
    Any,
}

impl ProfileKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Movie => "movie",
            Self::Series => "series",
            Self::Any => "any",
        }
    }

    pub fn parse(value: &str) -> Result<Self, CoreError> {
        match value {
            "movie" => Ok(Self::Movie),
            "series" => Ok(Self::Series),
            "any" => Ok(Self::Any),
            other => Err(CoreError::permanent(format!(
                "unknown profile kind: {other}"
            ))),
        }
    }
}

/// Release lifecycle state of a movie.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MovieStatus {
    Announced,
    InCinemas,
    Released,
}

impl MovieStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Announced => "announced",
            Self::InCinemas => "in_cinemas",
            Self::Released => "released",
        }
    }

    pub fn parse(value: &str) -> Result<Self, CoreError> {
        match value {
            "announced" => Ok(Self::Announced),
            "in_cinemas" => Ok(Self::InCinemas),
            "released" => Ok(Self::Released),
            other => Err(CoreError::permanent(format!(
                "unknown movie status: {other}"
            ))),
        }
    }
}

/// Numbering / release pattern of a TV series.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SeriesType {
    Standard,
    Daily,
    Anime,
}

impl SeriesType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Standard => "standard",
            Self::Daily => "daily",
            Self::Anime => "anime",
        }
    }

    pub fn parse(value: &str) -> Result<Self, CoreError> {
        match value {
            "standard" => Ok(Self::Standard),
            "daily" => Ok(Self::Daily),
            "anime" => Ok(Self::Anime),
            other => Err(CoreError::permanent(format!(
                "unknown series type: {other}"
            ))),
        }
    }
}

/// Broadcast lifecycle state of a TV series.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SeriesStatus {
    Continuing,
    Ended,
    Upcoming,
}

impl SeriesStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Continuing => "continuing",
            Self::Ended => "ended",
            Self::Upcoming => "upcoming",
        }
    }

    pub fn parse(value: &str) -> Result<Self, CoreError> {
        match value {
            "continuing" => Ok(Self::Continuing),
            "ended" => Ok(Self::Ended),
            "upcoming" => Ok(Self::Upcoming),
            other => Err(CoreError::permanent(format!(
                "unknown series status: {other}"
            ))),
        }
    }
}

/// Kind of on-disk imported media file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LibraryFileKind {
    Movie,
    Episode,
}

impl LibraryFileKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Movie => "movie",
            Self::Episode => "episode",
        }
    }

    pub fn parse(value: &str) -> Result<Self, CoreError> {
        match value {
            "movie" => Ok(Self::Movie),
            "episode" => Ok(Self::Episode),
            other => Err(CoreError::permanent(format!(
                "unknown library file kind: {other}"
            ))),
        }
    }
}

/// Granularity of a `wanted_jobs` row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WantedTargetKind {
    Movie,
    Season,
    Episode,
}

impl WantedTargetKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Movie => "movie",
            Self::Season => "season",
            Self::Episode => "episode",
        }
    }

    pub fn parse(value: &str) -> Result<Self, CoreError> {
        match value {
            "movie" => Ok(Self::Movie),
            "season" => Ok(Self::Season),
            "episode" => Ok(Self::Episode),
            other => Err(CoreError::permanent(format!(
                "unknown wanted target kind: {other}"
            ))),
        }
    }

    pub fn movie_key(movie_id: i64) -> String {
        format!("movie:{movie_id}")
    }

    pub fn season_key(series_id: i64, season: u32) -> String {
        format!("season:{series_id}:{season}")
    }

    pub fn episode_key(series_id: i64, season: u32, episode: u32) -> String {
        format!("ep:{series_id}:{season}:{episode}")
    }
}

/// Why a `wanted_jobs` row is queued.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WantedReason {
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

    pub fn parse(value: &str) -> Result<Self, CoreError> {
        match value {
            "missing" => Ok(Self::Missing),
            "cutoff_unmet" => Ok(Self::CutoffUnmet),
            "upgrade" => Ok(Self::Upgrade),
            "retry_after_fail" => Ok(Self::RetryAfterFail),
            other => Err(CoreError::permanent(format!(
                "unknown wanted reason: {other}"
            ))),
        }
    }
}

/// State machine of a `wanted_jobs` row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WantedState {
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

    pub fn parse(value: &str) -> Result<Self, CoreError> {
        match value {
            "waiting_air_date" => Ok(Self::WaitingAirDate),
            "wanted" => Ok(Self::Wanted),
            "searching" => Ok(Self::Searching),
            "held" => Ok(Self::Held),
            "grabbed" => Ok(Self::Grabbed),
            "paused" => Ok(Self::Paused),
            other => Err(CoreError::permanent(format!(
                "unknown wanted state: {other}"
            ))),
        }
    }
}

/// Audit event kind in `release_history`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ReleaseHistoryEventType {
    Grabbed,
    Imported,
    Upgraded,
    Failed,
    Deleted,
    Ignored,
}

impl ReleaseHistoryEventType {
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

    pub fn parse(value: &str) -> Result<Self, CoreError> {
        match value {
            "grabbed" => Ok(Self::Grabbed),
            "imported" => Ok(Self::Imported),
            "upgraded" => Ok(Self::Upgraded),
            "failed" => Ok(Self::Failed),
            "deleted" => Ok(Self::Deleted),
            "ignored" => Ok(Self::Ignored),
            other => Err(CoreError::permanent(format!(
                "unknown release history event type: {other}"
            ))),
        }
    }
}

/// Subtitle container/track format in `library_subtitles`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SubtitleFormat {
    Srt,
    Ass,
    Ssa,
    Vtt,
    Sub,
    Pgs,
    Embedded,
}

impl SubtitleFormat {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Srt => "srt",
            Self::Ass => "ass",
            Self::Ssa => "ssa",
            Self::Vtt => "vtt",
            Self::Sub => "sub",
            Self::Pgs => "pgs",
            Self::Embedded => "embedded",
        }
    }

    pub fn parse(value: &str) -> Result<Self, CoreError> {
        match value {
            "srt" => Ok(Self::Srt),
            "ass" => Ok(Self::Ass),
            "ssa" => Ok(Self::Ssa),
            "vtt" => Ok(Self::Vtt),
            "sub" => Ok(Self::Sub),
            "pgs" => Ok(Self::Pgs),
            "embedded" => Ok(Self::Embedded),
            other => Err(CoreError::permanent(format!(
                "unknown subtitle format: {other}"
            ))),
        }
    }
}

/// Row of `library_root_folders`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RootFolderRecord {
    pub id: i64,
    pub kind: CatalogMediaKind,
    pub path: String,
    pub created_at: Timestamp,
}

/// Row of `quality_profiles`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QualityProfileRecord {
    pub id: i64,
    pub kind: ProfileKind,
    pub name: String,
    pub cutoff_quality: String,
    pub upgrade_allowed: bool,
    pub items: Vec<String>,
    pub rules_json: String,
    pub is_default: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// Input for inserting or updating a `quality_profiles` row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveQualityProfile {
    pub id: Option<i64>,
    pub kind: ProfileKind,
    pub name: String,
    pub cutoff_quality: String,
    pub upgrade_allowed: bool,
    pub items: Vec<String>,
    pub rules_json: String,
    pub is_default: bool,
}

/// Row of `delay_profiles`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DelayProfileRecord {
    pub id: i64,
    pub name: String,
    pub preferred_protocol: String,
    pub delay_seconds: u64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// Input for inserting or updating a `delay_profiles` row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveDelayProfile {
    pub id: Option<i64>,
    pub name: String,
    pub preferred_protocol: String,
    pub delay_seconds: u64,
}

/// Row of `library_tags`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TagRecord {
    pub id: i64,
    pub label: String,
    pub created_at: Timestamp,
}

/// Row of `library_collections`, enriched with member movie ids.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CollectionRecord {
    pub id: i64,
    pub tmdb_id: u32,
    pub title: String,
    pub monitored: bool,
    pub root_folder_id: Option<i64>,
    pub quality_profile_id: Option<i64>,
    pub overview: Option<String>,
    pub poster: Option<String>,
    pub movie_ids: Vec<i64>,
    pub updated_at: Timestamp,
}

/// Input for creating or updating a TMDB movie collection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpsertCollection {
    pub tmdb_id: u32,
    pub title: String,
    pub monitored: bool,
    pub root_folder_id: Option<i64>,
    pub quality_profile_id: Option<i64>,
    pub overview: Option<String>,
    pub poster: Option<String>,
}

/// Row of `library_movies`, pre-joined with root folder, profile names, and collection.
#[derive(Debug, Clone, PartialEq)]
pub struct MovieRecord {
    pub id: i64,
    pub tmdb_id: u32,
    pub imdb_id: Option<String>,
    pub title: String,
    pub title_folded: String,
    pub original_title: Option<String>,
    pub aliases: Vec<String>,
    pub year: Option<u16>,
    pub runtime_minutes: Option<u32>,
    pub status: MovieStatus,
    pub minimum_availability: MovieStatus,
    pub release_date: Option<Timestamp>,
    pub digital_date: Option<Timestamp>,
    pub physical_date: Option<Timestamp>,
    pub overview: Option<String>,
    pub poster: Option<String>,
    pub backdrop: Option<String>,
    pub genres: Vec<String>,
    pub rating: Option<f32>,
    pub collection_id: Option<i64>,
    pub collection_tmdb_id: Option<u32>,
    pub collection_title: Option<String>,
    pub root_folder_id: i64,
    pub root_folder_path: Option<String>,
    pub folder_path: String,
    pub quality_profile_id: i64,
    pub quality_profile_name: Option<String>,
    pub delay_profile_id: Option<i64>,
    pub delay_profile_name: Option<String>,
    pub tags: Vec<String>,
    pub monitored: bool,
    pub has_file: bool,
    pub cutoff_met: bool,
    pub size_on_disk: i64,
    pub refreshed_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// Input for inserting a new row into `library_movies`.
#[derive(Debug, Clone, PartialEq)]
pub struct NewMovie {
    pub tmdb_id: u32,
    pub imdb_id: Option<String>,
    pub title: String,
    pub original_title: Option<String>,
    pub aliases: Vec<String>,
    pub year: Option<u16>,
    pub runtime_minutes: Option<u32>,
    pub status: MovieStatus,
    pub minimum_availability: MovieStatus,
    pub release_date: Option<Timestamp>,
    pub digital_date: Option<Timestamp>,
    pub physical_date: Option<Timestamp>,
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
}

/// Partial update for `library_movies`. `None` leaves the column unchanged.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MoviePatch {
    pub monitored: Option<bool>,
    pub quality_profile_id: Option<i64>,
    pub delay_profile_id: Option<Option<i64>>,
    pub root_folder_id: Option<i64>,
    pub folder_path: Option<String>,
    pub tags: Option<Vec<String>>,
    pub minimum_availability: Option<MovieStatus>,
    pub status: Option<MovieStatus>,
    pub release_date: Option<Option<Timestamp>>,
    pub digital_date: Option<Option<Timestamp>>,
    pub physical_date: Option<Option<Timestamp>>,
    pub overview: Option<Option<String>>,
    pub poster: Option<Option<String>>,
    pub rating: Option<Option<f32>>,
    pub refreshed_at: Option<Timestamp>,
}

/// Outcome of deleting a movie, including any on-disk file paths that belonged to it.
#[derive(Debug, Clone, PartialEq)]
pub struct DeletedMovieOutcome {
    pub movie: MovieRecord,
    pub file_paths: Vec<String>,
}

/// Row of `library_series`, pre-joined with root folder, profiles, and episode/disk counts.
#[derive(Debug, Clone, PartialEq)]
pub struct SeriesRecord {
    pub id: i64,
    pub tvdb_id: u32,
    pub tmdb_id: Option<u32>,
    pub imdb_id: Option<String>,
    pub title: String,
    pub title_folded: String,
    pub original_title: Option<String>,
    pub aliases: Vec<String>,
    pub year: Option<u16>,
    pub series_type: SeriesType,
    pub status: SeriesStatus,
    pub network: Option<String>,
    pub runtime_minutes: Option<u32>,
    pub overview: Option<String>,
    pub poster: Option<String>,
    pub backdrop: Option<String>,
    pub genres: Vec<String>,
    pub rating: Option<f32>,
    pub root_folder_id: i64,
    pub root_folder_path: Option<String>,
    pub folder_path: String,
    pub season_folder: bool,
    pub quality_profile_id: i64,
    pub quality_profile_name: Option<String>,
    pub delay_profile_id: Option<i64>,
    pub delay_profile_name: Option<String>,
    pub tags: Vec<String>,
    pub monitored: bool,
    pub next_air_date: Option<Timestamp>,
    pub size_on_disk: i64,
    pub season_count: u32,
    pub episode_file_count: u32,
    pub total_episode_count: u32,
    pub coverage_episode_count: u32,
    pub coverage_file_count: u32,
    pub refreshed_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// Input for inserting a new row into `library_series`.
#[derive(Debug, Clone, PartialEq)]
pub struct NewSeries {
    pub tvdb_id: u32,
    pub tmdb_id: Option<u32>,
    pub imdb_id: Option<String>,
    pub title: String,
    pub original_title: Option<String>,
    pub aliases: Vec<String>,
    pub year: Option<u16>,
    pub series_type: SeriesType,
    pub status: SeriesStatus,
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
    pub next_air_date: Option<Timestamp>,
}

/// Partial update for `library_series`. `None` leaves the column unchanged.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SeriesPatch {
    pub monitored: Option<bool>,
    pub quality_profile_id: Option<i64>,
    pub delay_profile_id: Option<Option<i64>>,
    pub root_folder_id: Option<i64>,
    pub folder_path: Option<String>,
    pub season_folder: Option<bool>,
    pub tags: Option<Vec<String>>,
    pub status: Option<SeriesStatus>,
    pub next_air_date: Option<Option<Timestamp>>,
    pub overview: Option<Option<String>>,
    pub poster: Option<Option<String>>,
    pub rating: Option<Option<f32>>,
    pub refreshed_at: Option<Timestamp>,
}

/// Outcome of deleting a series, including any on-disk file paths that belonged to it.
#[derive(Debug, Clone, PartialEq)]
pub struct DeletedSeriesOutcome {
    pub series: SeriesRecord,
    pub file_paths: Vec<String>,
}

/// Row of `library_seasons`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeasonRecord {
    pub series_id: i64,
    pub season_number: u32,
    pub monitored: bool,
    pub poster: Option<String>,
    pub overview: Option<String>,
}

/// Input for inserting or updating a `library_seasons` row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewSeason {
    pub season_number: u32,
    pub monitored: bool,
    pub poster: Option<String>,
    pub overview: Option<String>,
}

/// Row of `library_episodes`, enriched with linked file path & quality when `file_id` is set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EpisodeRecord {
    pub id: i64,
    pub series_id: i64,
    pub season_number: u32,
    pub episode_number: u32,
    pub absolute_number: Option<u32>,
    pub title: String,
    pub overview: Option<String>,
    pub air_date: Option<Timestamp>,
    pub air_date_utc: Option<String>,
    pub monitored: bool,
    pub has_file: bool,
    pub cutoff_met: bool,
    pub file_id: Option<i64>,
    pub file_path: Option<String>,
    pub file_quality: Option<String>,
    pub updated_at: Timestamp,
}

/// Input for inserting or updating a `library_episodes` row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewEpisode {
    pub season_number: u32,
    pub episode_number: u32,
    pub absolute_number: Option<u32>,
    pub title: String,
    pub overview: Option<String>,
    pub air_date: Option<Timestamp>,
    pub air_date_utc: Option<String>,
    pub monitored: bool,
}

/// Episode row joined with parent series summary for `missing`, `cutoff_unmet`, and `calendar`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EpisodeWithSeriesRecord {
    pub episode: EpisodeRecord,
    pub series_title: String,
    pub series_year: Option<u16>,
    pub tvdb_id: u32,
    pub tmdb_id: Option<u32>,
}

/// Row of `library_files`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryFileRecord {
    pub id: i64,
    pub kind: LibraryFileKind,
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
    pub probed_json: String,
    pub release_group: Option<String>,
    pub original_release: Option<String>,
    pub acquisition_id: Option<String>,
    pub placed_kind: String,
    pub imported_at: Timestamp,
}

/// Metadata for importing a movie file into `library_files`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewMovieFile {
    pub movie_id: i64,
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
    pub probed_json: String,
    pub release_group: Option<String>,
    pub original_release: Option<String>,
    pub acquisition_id: Option<String>,
    pub placed_kind: String,
}

/// Metadata for importing an episode file (1..N episodes) into `library_files`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewEpisodeFile {
    pub series_id: i64,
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
    pub probed_json: String,
    pub release_group: Option<String>,
    pub original_release: Option<String>,
    pub acquisition_id: Option<String>,
    pub placed_kind: String,
}

/// Result of atomically registering an imported file (and swapping out any superseded file).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileImportOutcome {
    pub file: LibraryFileRecord,
    /// True when this import replaced at least one prior file on the target movie/episodes.
    pub upgraded: bool,
    /// Distinct old `absolute_path`s that were superseded and removed from `library_files`,
    /// ready for the caller to unlink on disk.
    pub superseded_paths: Vec<String>,
}

/// Row of `wanted_jobs`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WantedJobRecord {
    pub id: i64,
    pub target_key: String,
    pub kind: WantedTargetKind,
    pub movie_id: Option<i64>,
    pub series_id: Option<i64>,
    pub season_number: Option<u32>,
    pub episode_number: Option<u32>,
    pub reason: WantedReason,
    pub state: WantedState,
    pub eligible_at: Timestamp,
    pub last_searched_at: Option<Timestamp>,
    pub next_search_at: Timestamp,
    pub attempts: u32,
    pub active_acq_id: Option<String>,
    pub held_candidate_json: Option<String>,
    pub hold_until: Option<Timestamp>,
    pub last_error: Option<String>,
    pub updated_at: Timestamp,
}

/// Input for inserting or updating a `wanted_jobs` row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpsertWantedJob {
    pub target_key: String,
    pub kind: WantedTargetKind,
    pub movie_id: Option<i64>,
    pub series_id: Option<i64>,
    pub season_number: Option<u32>,
    pub episode_number: Option<u32>,
    pub reason: WantedReason,
    pub state: WantedState,
    pub eligible_at: Timestamp,
    pub next_search_at: Timestamp,
}

/// Row of `release_history`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseHistoryRecord {
    pub id: i64,
    pub kind: CatalogMediaKind,
    pub movie_id: Option<i64>,
    pub series_id: Option<i64>,
    pub season_number: Option<u32>,
    pub episode_number: Option<u32>,
    pub event_type: ReleaseHistoryEventType,
    pub release_title: String,
    pub quality_name: Option<String>,
    pub score: Option<i32>,
    pub source_id: Option<String>,
    pub dedupe_key: Option<String>,
    pub info_hash: Option<String>,
    pub acquisition_id: Option<String>,
    pub file_path: Option<String>,
    pub message: Option<String>,
    pub created_at: Timestamp,
}

/// Input for recording a `release_history` event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewReleaseHistory {
    pub kind: CatalogMediaKind,
    pub movie_id: Option<i64>,
    pub series_id: Option<i64>,
    pub season_number: Option<u32>,
    pub episode_number: Option<u32>,
    pub event_type: ReleaseHistoryEventType,
    pub release_title: String,
    pub quality_name: Option<String>,
    pub score: Option<i32>,
    pub source_id: Option<String>,
    pub dedupe_key: Option<String>,
    pub info_hash: Option<String>,
    pub acquisition_id: Option<String>,
    pub file_path: Option<String>,
    pub message: Option<String>,
}

/// Row of `blocklist`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlocklistRecord {
    pub id: i64,
    pub kind: CatalogMediaKind,
    pub movie_id: Option<i64>,
    pub series_id: Option<i64>,
    pub release_title: String,
    pub quality_name: Option<String>,
    pub dedupe_key: String,
    pub info_hash: Option<String>,
    pub reason: String,
    pub expires_at: Option<Timestamp>,
    pub created_at: Timestamp,
}

/// Input for inserting a `blocklist` entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewBlocklistEntry {
    pub kind: CatalogMediaKind,
    pub movie_id: Option<i64>,
    pub series_id: Option<i64>,
    pub release_title: String,
    pub quality_name: Option<String>,
    pub dedupe_key: String,
    pub info_hash: Option<String>,
    pub reason: String,
    pub expires_at: Option<Timestamp>,
}

/// Row of `library_subtitles`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibrarySubtitleRecord {
    pub id: i64,
    pub file_id: i64,
    pub language: String,
    pub format: SubtitleFormat,
    pub path: Option<String>,
    pub provider: Option<String>,
    pub score: i32,
    pub hearing_impaired: bool,
    pub forced: bool,
    pub created_at: Timestamp,
}

/// Input for inserting a `library_subtitles` row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewLibrarySubtitle {
    pub file_id: i64,
    pub language: String,
    pub format: SubtitleFormat,
    pub path: Option<String>,
    pub provider: Option<String>,
    pub score: i32,
    pub hearing_impaired: bool,
    pub forced: bool,
}
