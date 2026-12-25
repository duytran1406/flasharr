//! Library managers: Sonarr and Radarr.
//!
//! ADR 0010 added the read methods and closed with "the library API is
//! read-only". ADR 0013 supersedes that line: this module gains the per-title
//! writes, and the instance-level operations live on a second trait,
//! [`LibraryAdmin`], so a caller that only reads a title cannot reach a queue
//! or a profile.
//!
//! Adding a **field** to a struct here is allowed (ADR 0008); adding a
//! **method** to a trait is not, which is why this file needed ADR 0013.

use std::time::Duration;

use async_trait::async_trait;

use crate::domain::{
    ids::AcquisitionId,
    media::{MediaRef, Target},
    time::Timestamp,
    CoreError,
};

/// Which library manager.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LibraryKind {
    Sonarr,
    Radarr,
}

impl LibraryKind {
    /// `series` for Sonarr, `movies` for Radarr, as the routes spell it.
    pub fn path(self) -> &'static str {
        match self {
            Self::Sonarr => "series",
            Self::Radarr => "movies",
        }
    }

    /// `series` for Sonarr, `movie` for Radarr, as a `MediaKind` spells it.
    pub fn media_kind(self) -> crate::domain::media::MediaKind {
        match self {
            Self::Sonarr => crate::domain::media::MediaKind::Series,
            Self::Radarr => crate::domain::media::MediaKind::Movie,
        }
    }
}

/// A title as the library manager knows it.
#[derive(Debug, Clone, PartialEq)]
pub struct LibraryItem {
    /// The manager's own id for the series or movie.
    pub library_id: i64,
    pub monitored: bool,
    /// True when the manager already has a file for the wanted part.
    pub has_file: bool,
    /// The manager's folder for this title, as the manager sees the path.
    pub path: Option<String>,
    /// Quality profile name, when the manager exposes it.
    pub quality_profile: Option<String>,
    /// Delay profile name, when the manager exposes it.
    pub delay_profile: Option<String>,
    /// Tags the manager has on this title.
    pub tags: Vec<String>,
    /// Root folder path of this title.
    pub root_folder_path: Option<String>,
    /// Bytes on disk, when the manager reports it.
    pub size_on_disk: Option<i64>,
    /// Series status (`continuing`/`ended`/`upcoming`) or movie release status.
    pub status: Option<String>,
    /// Genre labels.
    pub genres: Vec<String>,
    /// Community rating.
    pub rating: Option<f32>,
    /// Poster image path.
    pub poster: Option<String>,
    /// TMDB id (always on Radarr; Sonarr is TVDB-only).
    pub tmdb_id: Option<u32>,
    /// TVDB id (always on Sonarr).
    pub tvdb_id: Option<u32>,
    /// Radarr collection membership.
    pub collection: Option<CollectionRef>,
}

/// Files that were placed and should be imported.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlacedFiles {
    pub acquisition: AcquisitionId,
    pub media: MediaRef,
    pub target: Target,
    /// The placed files, as the library manager sees their paths.
    pub paths: Vec<String>,
}

/// The manager's handle for an import request.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ImportTicket(pub String);

/// Where an import stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImportStatus {
    Pending,
    Imported,
    Failed { message: String },
}

/// One title in the library, as a list shows it (ADR 0010).
#[derive(Debug, Clone, PartialEq)]
pub struct LibraryEntry {
    /// The manager's own id for the series or movie.
    pub library_id: i64,
    pub kind: LibraryKind,
    pub title: String,
    pub year: Option<u16>,
    pub monitored: bool,
    /// True when the manager has at least one file for it.
    pub has_file: bool,
    /// The manager's folder for this title.
    pub path: Option<String>,
    /// Series only.
    pub season_count: Option<u32>,
    /// Series only: how many episodes have a file.
    pub episode_file_count: Option<u32>,
    /// Series only: total episodes (for "missing" count).
    pub total_episode_count: Option<u32>,
    /// Regular episodes, excluding only known future episodes without a file.
    pub coverage_episode_count: Option<u32>,
    /// Regular episodes with a file, including early releases.
    pub coverage_file_count: Option<u32>,
    /// Movies only.
    pub runtime_minutes: Option<u32>,
    /// When the next episode airs, or when the movie came out.
    pub air_date: Option<Timestamp>,
    /// Quality profile name, when the manager exposes it.
    pub quality_profile: Option<String>,
    /// Delay profile name, when the manager exposes it.
    pub delay_profile: Option<String>,
    /// Tags the manager has on this title.
    pub tags: Vec<String>,
    /// Root folder path of this title.
    pub root_folder_path: Option<String>,
    /// Bytes on disk, when the manager reports it.
    pub size_on_disk: Option<i64>,
    /// Series: `continuing`/`ended`/`upcoming`. Movie: `released`/`inCinemas`/`announced`.
    pub status: Option<String>,
    /// Genre labels, as the manager names them.
    pub genres: Vec<String>,
    /// Community rating (0-10 scale on both apps).
    pub rating: Option<f32>,
    /// Poster image path, served through the server's image proxy.
    pub poster: Option<String>,
    /// TMDB id, when known (always on Radarr; Sonarr is TVDB-only).
    pub tmdb_id: Option<u32>,
    /// TVDB id, when known (always on Sonarr; Radarr rarely carries it).
    pub tvdb_id: Option<u32>,
    /// Radarr collection membership; Sonarr has no collection concept.
    pub collection: Option<CollectionRef>,
}

/// A Radarr collection a movie belongs to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CollectionRef {
    pub tmdb_id: u32,
    pub name: String,
}

/// One episode of a series (ADR 0010).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryEpisode {
    pub season: u32,
    pub episode: u32,
    pub title: String,
    pub air_date: Option<Timestamp>,
    pub monitored: bool,
    pub has_file: bool,
    pub cutoff_met: bool,
    pub overview: Option<String>,
    /// The manager's id for the episode's file, when it has one.
    pub file_id: Option<i64>,
    /// The file path, when it has one.
    pub file_path: Option<String>,
}

/// One configured library manager.
#[async_trait]
pub trait LibraryManager: Send + Sync {
    /// Sonarr or Radarr.
    fn kind(&self) -> LibraryKind;

    /// The manager's entry for a title. `Ok(None)` only when the manager answered
    /// that it does not have it; any failure to ask is an error, never `None`.
    async fn lookup(&self, media: &MediaRef) -> Result<Option<LibraryItem>, CoreError>;

    /// Asks the manager to import placed files. Asking twice for the same
    /// acquisition returns the same ticket.
    async fn request_import(&self, placed: &PlacedFiles) -> Result<ImportTicket, CoreError>;

    /// Where an import stands. Read-only. An upgrade counts as imported only when
    /// the new file replaced the old one, not because a file already existed.
    async fn import_status(&self, ticket: &ImportTicket) -> Result<ImportStatus, CoreError>;

    /// The whole library of one kind. `kind` must be this manager's own; a
    /// mismatch is an error, never an empty list (ADR 0010).
    async fn all(&self, kind: LibraryKind) -> Result<Vec<LibraryEntry>, CoreError>;

    /// The episodes of one series. A movie manager has none.
    async fn episodes(&self, library_id: i64) -> Result<Vec<LibraryEpisode>, CoreError>;

    /// Titles airing (or releasing) between `from` and `to`, inclusive.
    async fn calendar(
        &self,
        from: Timestamp,
        to: Timestamp,
    ) -> Result<Vec<LibraryEntry>, CoreError>;

    /// How long a caller may hold a list from this manager before asking again.
    fn cache_ttl(&self) -> Duration;

    // --- Per-title writes (ADR 0013) -------------------------------------

    /// Adds a title. The lookup and the create are one operation, as the *arr
    /// apps do it: look the title up by its external id, then create it with
    /// `options`.
    async fn add(&self, media: &MediaRef, options: &AddOptions) -> Result<LibraryItem, CoreError>;

    /// Changes only the fields `patch` sets; a field left `None` is untouched.
    async fn update(&self, library_id: i64, patch: &LibraryPatch)
        -> Result<LibraryItem, CoreError>;

    /// Deletes a title. `delete_files` removes the files with it;
    /// `add_import_list_exclusion` stops the *arr app re-adding it.
    async fn remove(
        &self,
        library_id: i64,
        options: &RemoveOptions,
    ) -> Result<RemoveOutcome, CoreError>;

    /// Multi-select edit in the library grid.
    async fn bulk_update(&self, ids: &[i64], patch: &LibraryPatch) -> Result<usize, CoreError>;

    /// Multi-select delete.
    async fn bulk_remove(
        &self,
        ids: &[i64],
        options: &RemoveOptions,
    ) -> Result<RemoveOutcome, CoreError>;

    /// Monitors or unmonitors the series, season or episodes in `scope`.
    async fn set_monitored(&self, scope: &MonitorScope) -> Result<usize, CoreError>;

    /// "Search now" from a detail page: the *arr app searches the target.
    async fn search(
        &self,
        media: &MediaRef,
        target: &SearchTarget,
    ) -> Result<CommandTicket, CoreError>;

    /// Re-reads metadata from the indexer for one title.
    async fn refresh(&self, library_id: i64) -> Result<CommandTicket, CoreError>;

    /// Applies the naming config to the title's files.
    async fn rename(&self, scope: &RenameScope) -> Result<CommandTicket, CoreError>;

    /// Manual import: list the unmatched files in `options`, then apply the
    /// chosen mappings. Two steps, like `add`.
    async fn import_files(
        &self,
        library_id: i64,
        options: &ImportOptions,
    ) -> Result<Vec<ImportedFile>, CoreError>;

    /// Deletes one episode or movie file. The title stays.
    async fn remove_file(&self, library_id: i64, file_id: i64) -> Result<(), CoreError>;
}

/// Instance-level operations (ADR 0013). Implemented by the same object as
/// [`LibraryManager`] and handed over by the same registry entry.
#[async_trait]
pub trait LibraryAdmin: Send + Sync {
    /// Sonarr or Radarr.
    fn kind(&self) -> LibraryKind;

    /// The current activity queue.
    async fn queue(&self) -> Result<Vec<QueueItem>, CoreError>;

    /// Removes one queue item.
    async fn remove_from_queue(&self, queue_id: i64) -> Result<(), CoreError>;

    /// Grabs one queue item.
    async fn grab(&self, queue_id: i64) -> Result<(), CoreError>;

    /// Clears the blocklist in bulk.
    async fn clear_blocklist(&self) -> Result<usize, CoreError>;

    /// Recent history.
    async fn history(&self) -> Result<Vec<HistoryItem>, CoreError>;

    /// Retries a failed import.
    async fn resolve_failed_import(&self, history_id: i64) -> Result<(), CoreError>;

    /// The blocklist.
    async fn blocklist(&self) -> Result<Vec<BlocklistItem>, CoreError>;

    /// Removes one blocklist entry.
    async fn remove_blocklist(&self, blocklist_id: i64) -> Result<(), CoreError>;

    /// Wanted: missing.
    async fn missing(&self) -> Result<Vec<WantedItem>, CoreError>;

    /// Wanted: cutoff unmet.
    async fn cutoff(&self) -> Result<Vec<WantedItem>, CoreError>;

    /// Searches every missing or cutoff-unmet title.
    async fn search_missing(&self, cutoff: bool) -> Result<CommandTicket, CoreError>;

    /// Root folders.
    async fn root_folders(&self) -> Result<Vec<RootFolder>, CoreError>;

    /// Adds a root folder.
    async fn add_root_folder(&self, path: &str) -> Result<RootFolder, CoreError>;

    /// Removes a root folder.
    async fn remove_root_folder(&self, id: i64) -> Result<(), CoreError>;

    /// Quality profiles.
    async fn quality_profiles(&self) -> Result<Vec<QualityProfile>, CoreError>;

    /// Saves a quality profile: `POST` when the id is new, `PUT` when it exists.
    async fn save_quality_profile(
        &self,
        profile: &QualityProfile,
    ) -> Result<QualityProfile, CoreError>;

    /// Deletes a quality profile. A profile a title still uses is refused by
    /// the *arr app; that refusal surfaces as a readable error.
    async fn delete_quality_profile(&self, id: i64) -> Result<(), CoreError>;

    /// Delay profiles.
    async fn delay_profiles(&self) -> Result<Vec<DelayProfile>, CoreError>;

    /// Saves a delay profile.
    async fn save_delay_profile(&self, profile: &DelayProfile) -> Result<DelayProfile, CoreError>;

    /// Deletes a delay profile.
    async fn delete_delay_profile(&self, id: i64) -> Result<(), CoreError>;

    /// Tags.
    async fn tags(&self) -> Result<Vec<Tag>, CoreError>;

    /// Adds a tag.
    async fn add_tag(&self, label: &str) -> Result<Tag, CoreError>;

    /// Renames a tag.
    async fn rename_tag(&self, id: i64, label: &str) -> Result<Tag, CoreError>;

    /// Deletes a tag.
    async fn remove_tag(&self, id: i64) -> Result<(), CoreError>;

    /// Radarr collections. Sonarr returns an empty list.
    async fn collections(&self) -> Result<Vec<Collection>, CoreError>;

    /// Updates one collection.
    async fn update_collection(&self, collection: &Collection) -> Result<Collection, CoreError>;

    /// Bulk-updates collections.
    async fn bulk_update_collections(&self, ids: &[i64]) -> Result<usize, CoreError>;

    /// Free space on the root folders.
    async fn disk_space(&self) -> Result<Vec<DiskSpace>, CoreError>;

    /// Health issues.
    async fn health(&self) -> Result<Vec<InstanceHealth>, CoreError>;

    /// System status (version, build time, ...).
    async fn status(&self) -> Result<InstanceStatus, CoreError>;

    /// Scheduled tasks. The names here are what [`LibraryAdmin::run_task`]
    /// accepts.
    async fn tasks(&self) -> Result<Vec<ScheduledTask>, CoreError>;

    /// Runs one scheduled task by name. Shutdown, restart and backup restore
    /// are not scheduled tasks and stay out of scope (ADR 0013).
    async fn run_task(&self, task_name: &str) -> Result<CommandTicket, CoreError>;
}

// --- Per-title write structs (ADR 0013) ---------------------------------

/// What to create when adding a title.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AddOptions {
    /// Root folder id, as the *arr app numbers it.
    pub root_folder_id: Option<i64>,
    pub quality_profile_id: Option<i64>,
    pub monitored: Option<bool>,
    pub tags: Vec<String>,
    /// One folder per season.
    pub season_folder: Option<bool>,
    /// Search for the title as soon as it is added.
    pub search_on_add: Option<bool>,
}

/// A change to one title. A `None` field is untouched.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LibraryPatch {
    pub monitored: Option<bool>,
    pub quality_profile_id: Option<i64>,
    pub tags: Option<Vec<String>>,
    /// The manager moves the files when this changes (unless `move_files` is `Some(false)`).
    pub root_folder_id: Option<i64>,
    /// Whether changing `root_folder_id` migrates existing files on disk (`true` by default).
    pub move_files: Option<bool>,
    /// Series only: organize episodes into `Season XX` subfolders.
    pub season_folder: Option<bool>,
    /// Movies only: `announced`, `in_cinemas`, or `released`.
    pub minimum_availability: Option<String>,
}

/// What a delete does.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RemoveOptions {
    pub delete_files: bool,
    pub add_import_list_exclusion: bool,
}

/// The outcome of a delete: how many files went with the title.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RemoveOutcome {
    pub files_removed: u32,
}

/// What to monitor or unmonitor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MonitorScope {
    /// The whole series.
    Series { library_id: i64, monitored: bool },
    /// One season of one series.
    Season {
        library_id: i64,
        season: u32,
        monitored: bool,
    },
    /// Specific episodes.
    Episodes {
        library_id: i64,
        episodes: Vec<(u32, u32)>,
        monitored: bool,
    },
}

impl MonitorScope {
    /// The series id, whatever the scope is.
    pub fn library_id(&self) -> i64 {
        match self {
            Self::Series { library_id, .. }
            | Self::Season { library_id, .. }
            | Self::Episodes { library_id, .. } => *library_id,
        }
    }

    /// Whether the scope monitors or unmonitors.
    pub fn monitored(&self) -> bool {
        match self {
            Self::Series { monitored, .. }
            | Self::Season { monitored, .. }
            | Self::Episodes { monitored, .. } => *monitored,
        }
    }
}

/// What a "search now" targets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SearchTarget {
    Movie,
    Series,
    Season { season: u32 },
    Episode { season: u32, episode: u32 },
}

/// What a rename applies to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RenameScope {
    Series { library_id: i64 },
    Movie { library_id: i64 },
}

/// What a manual import looks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportOptions {
    /// The folder to scan, as the *arr app sees it.
    pub folder: Option<String>,
    /// The files to import, when the caller already picked them.
    pub files: Vec<String>,
    /// True to import as an upgrade.
    pub upgrade: bool,
}

/// One file a manual import linked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportedFile {
    pub path: String,
    pub quality: Option<String>,
}

/// A command the *arr app is running. The caller can poll it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CommandTicket(pub String);

// --- Admin structs (ADR 0013) -------------------------------------------

/// One queue item.
#[derive(Debug, Clone, PartialEq)]
pub struct QueueItem {
    pub id: i64,
    pub title: String,
    pub status: String,
    pub progress: f64,
    pub size: i64,
    pub size_left: i64,
    pub eta: i64,
    pub kind: LibraryKind,
}

/// One history event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryItem {
    pub id: i64,
    pub title: String,
    pub event_type: String,
    pub quality: Option<String>,
    pub downloaded: Option<String>,
    pub kind: LibraryKind,
    pub failed: bool,
}

/// One blocklist entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlocklistItem {
    pub id: i64,
    pub title: String,
    pub quality: Option<String>,
    pub kind: LibraryKind,
}

/// One wanted item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WantedItem {
    pub id: i64,
    pub title: String,
    pub year: Option<u16>,
    pub kind: LibraryKind,
    pub monitored: bool,
    pub has_file: bool,
}

/// One root folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RootFolder {
    pub id: i64,
    pub path: String,
    pub free_space: Option<i64>,
}

/// One quality profile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QualityProfile {
    pub id: i64,
    pub name: String,
    /// The qualities the profile allows, as the *arr app names them.
    pub items: Vec<String>,
}

/// One delay profile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DelayProfile {
    pub id: i64,
    pub name: String,
    pub delay_seconds: u64,
    pub preferred_protocol: String,
}

/// One tag.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tag {
    pub id: i64,
    pub label: String,
}

/// One Radarr collection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Collection {
    pub id: i64,
    pub title: String,
    pub tmdb_id: Option<u32>,
    /// The movies in the collection.
    pub movie_ids: Vec<i64>,
}

/// Free space on one root folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiskSpace {
    pub path: String,
    pub free_space: i64,
    pub total_space: i64,
}

/// One health issue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstanceHealth {
    pub source: String,
    pub message: String,
    pub kind: String,
}

/// System status.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstanceStatus {
    pub version: String,
    pub build_time: Option<String>,
    pub os: Option<String>,
    pub branch: Option<String>,
}

/// One scheduled task.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScheduledTask {
    pub name: String,
    pub interval: Option<String>,
    pub last_execution: Option<Timestamp>,
    pub next_execution: Option<Timestamp>,
}
