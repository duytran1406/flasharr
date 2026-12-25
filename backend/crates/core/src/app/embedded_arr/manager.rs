//! In-process [`LibraryManager`] + [`LibraryAdmin`] implementation (`KR2.3`).
//!
//! Two instances of [`EmbeddedLibraryManager`] — one parameterized with
//! [`LibraryKind::Radarr`] (Movies) and one with [`LibraryKind::Sonarr`] (Series) —
//! satisfy all `LibraryManager` and `LibraryAdmin` operations in-process against
//! [`EmbeddedCatalogStore`] and [`FileOps`], with `<1 ms` synchronous post-placement
//! import and zero external Sonarr/Radarr containers or loopback emulation.

mod admin_activity;
mod admin_config;
mod commands;
mod read;
mod write;

pub use commands::{expected_episode_relative_path, expected_movie_relative_path};

#[cfg(test)]
mod tests;

use std::{
    collections::{HashMap, HashSet},
    path::Path,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex,
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use async_trait::async_trait;

use crate::{
    domain::{
        media::{MediaRef, Target},
        time::Timestamp,
        CoreError,
    },
    ports::{
        subtitles::SubtitleCatalogStore, AcquisitionRepo, AddOptions, BlocklistItem, Clock,
        Collection, CommandTicket, DelayProfile, DiskSpace, FileOps, HistoryItem, ImportOptions,
        ImportStatus, ImportTicket, ImportedFile, InstanceHealth, InstanceStatus, LibraryAdmin,
        LibraryEntry, LibraryEpisode, LibraryItem, LibraryKind, LibraryManager, LibraryPatch,
        MetadataProvider, MonitorScope, PlacedFiles, QualityProfile, QueueItem, RemoveOptions,
        RemoveOutcome, RenameScope, RootFolder, ScheduledTask, SearchTarget, Tag, WantedItem,
    },
};

use super::{
    importer::{self, ImporterContext},
    store_port::EmbeddedCatalogStore,
};

/// Callback hook allowing `EmbeddedLibraryManager` to trigger real background or
/// on-demand searches and scheduled automation tasks when wired in `flasharr-server`.
#[async_trait]
pub trait EmbeddedAutomationTrigger: Send + Sync {
    /// Trigger an immediate search for a specific movie, series, season, or episode.
    async fn trigger_search(
        &self,
        kind: LibraryKind,
        library_id: i64,
        media: &MediaRef,
        target: &SearchTarget,
    ) -> Result<CommandTicket, CoreError>;

    /// Trigger a search across missing (`cutoff == false`) or cutoff-unmet (`cutoff == true`) items.
    async fn trigger_search_missing(
        &self,
        kind: LibraryKind,
        cutoff: bool,
    ) -> Result<CommandTicket, CoreError>;

    /// Trigger one named scheduled task (`rss_sync`, `wanted_search`, `air_date_gates`,
    /// `metadata_refresh`, `library_rescan`).
    async fn trigger_task(
        &self,
        kind: LibraryKind,
        task_name: &str,
    ) -> Result<CommandTicket, CoreError>;

    /// Immediately promote and grab a held delay-profile candidate.
    async fn trigger_grab_held(
        &self,
        kind: LibraryKind,
        wanted_job_id: i64,
    ) -> Result<(), CoreError> {
        let _ = (kind, wanted_job_id);
        Ok(())
    }

    /// Optional live scheduled-task snapshot from the attached automation loop runner.
    fn scheduled_tasks(&self) -> Option<Vec<ScheduledTask>> {
        None
    }
}

/// Optional OS-level filesystem capacity probe (`statvfs`). When omitted,
/// `EmbeddedLibraryManager` computes `DiskSpace` directly through [`FileOps`].
pub trait DiskSpaceProbe: Send + Sync {
    /// Returns `(free_bytes, total_bytes)` for `path`.
    fn probe(&self, path: &Path) -> Result<(i64, i64), CoreError>;
}

struct StdSystemClock;

impl Clock for StdSystemClock {
    fn now(&self) -> Timestamp {
        let ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .ok()
            .and_then(|d| i64::try_from(d.as_millis()).ok())
            .unwrap_or(0);
        Timestamp(ms)
    }
}

#[derive(Default)]
pub(super) struct QueueIdMap {
    next_id: i64,
    acq_to_qid: HashMap<String, i64>,
    qid_to_acq: HashMap<i64, String>,
}

impl QueueIdMap {
    const OFFSET: i64 = 1_000_000;

    pub(super) fn id_for(&mut self, acq_id: &str) -> i64 {
        if let Some(&existing) = self.acq_to_qid.get(acq_id) {
            return existing;
        }
        if self.next_id < Self::OFFSET {
            self.next_id = Self::OFFSET;
        }
        self.next_id += 1;
        let qid = self.next_id;
        self.acq_to_qid.insert(acq_id.to_owned(), qid);
        self.qid_to_acq.insert(qid, acq_id.to_owned());
        qid
    }

    pub(super) fn acq_for(&self, qid: i64) -> Option<String> {
        self.qid_to_acq.get(&qid).cloned()
    }
}

/// Construction dependencies for [`EmbeddedLibraryManager`].
pub struct EmbeddedLibraryParts {
    pub kind: LibraryKind,
    pub store: Arc<dyn EmbeddedCatalogStore>,
    pub files: Arc<dyn FileOps>,
}

/// In-process movie (`LibraryKind::Radarr`) or TV series (`LibraryKind::Sonarr`) manager.
pub struct EmbeddedLibraryManager {
    pub(super) kind: LibraryKind,
    pub(super) store: Arc<dyn EmbeddedCatalogStore>,
    pub(super) subtitle_store: Option<Arc<dyn SubtitleCatalogStore>>,
    pub(super) files: Arc<dyn FileOps>,
    pub(super) clock: Arc<dyn Clock>,
    pub(super) metadata: Option<Arc<dyn MetadataProvider>>,
    pub(super) bus: Option<Arc<crate::app::events::EventBus>>,
    pub(super) acquisitions: Option<Arc<dyn AcquisitionRepo>>,
    pub(super) automation: Option<Arc<dyn EmbeddedAutomationTrigger>>,
    pub(super) disk_probe: Option<Arc<dyn DiskSpaceProbe>>,
    pub(super) importer_tickets: Mutex<HashMap<String, ImportStatus>>,
    pub(super) queue_ids: Mutex<QueueIdMap>,
    pub(super) task_runs: Mutex<HashMap<String, i64>>,
    pub(super) cmd_seq: AtomicU64,
}

impl EmbeddedLibraryManager {
    /// Creates an embedded library manager for `kind` (`Radarr` = Movies, `Sonarr` = Series).
    pub fn new(
        kind: LibraryKind,
        store: Arc<dyn EmbeddedCatalogStore>,
        files: Arc<dyn FileOps>,
    ) -> Self {
        Self {
            kind,
            store,
            subtitle_store: None,
            files,
            clock: Arc::new(StdSystemClock),
            metadata: None,
            bus: None,
            acquisitions: None,
            automation: None,
            disk_probe: None,
            importer_tickets: Mutex::new(HashMap::new()),
            queue_ids: Mutex::new(QueueIdMap::default()),
            task_runs: Mutex::new(HashMap::new()),
            cmd_seq: AtomicU64::new(1),
        }
    }

    /// Creates an embedded library manager from [`EmbeddedLibraryParts`].
    pub fn from_parts(parts: EmbeddedLibraryParts) -> Self {
        Self::new(parts.kind, parts.store, parts.files)
    }

    /// Attaches a deterministic or custom [`Clock`].
    pub fn with_clock(mut self, clock: Arc<dyn Clock>) -> Self {
        self.clock = clock;
        self
    }

    /// Attaches a [`MetadataProvider`] (TMDB / TVDB) for `add` and `refresh`.
    pub fn with_metadata(mut self, metadata: Arc<dyn MetadataProvider>) -> Self {
        self.metadata = Some(metadata);
        self
    }

    /// Publishes collection projection invalidations after movie metadata writes.
    pub fn with_event_bus(mut self, bus: Arc<crate::app::events::EventBus>) -> Self {
        self.bus = Some(bus);
        self
    }

    pub(super) fn collection_updated(&self) {
        if let Some(bus) = &self.bus {
            bus.publish(
                crate::domain::event::Topic::Acquisition,
                crate::domain::event::DomainEvent::SettingsChanged {
                    section: "library_collections".into(),
                },
            );
        }
    }

    /// Attaches [`AcquisitionRepo`] so `LibraryAdmin::queue` projects live downloads
    /// and `importer` resolves original release titles.
    pub fn with_acquisitions(mut self, acquisitions: Arc<dyn AcquisitionRepo>) -> Self {
        self.acquisitions = Some(acquisitions);
        self
    }

    /// Attaches [`EmbeddedAutomationTrigger`] for on-demand searches and scheduled tasks.
    pub fn with_automation(mut self, automation: Arc<dyn EmbeddedAutomationTrigger>) -> Self {
        self.automation = Some(automation);
        self
    }

    /// Attaches an OS [`DiskSpaceProbe`] for root-folder capacity checks.
    pub fn with_disk_probe(mut self, probe: Arc<dyn DiskSpaceProbe>) -> Self {
        self.disk_probe = Some(probe);
        self
    }

    /// Attaches a [`SubtitleCatalogStore`] so per-title refresh reconciles moved sidecar paths.
    pub fn with_subtitle_store(mut self, subtitle_store: Arc<dyn SubtitleCatalogStore>) -> Self {
        self.subtitle_store = Some(subtitle_store);
        self
    }

    /// Returns the set of episode numbers in `season` that already have an imported
    /// local file for the series matching `tmdb_or_tvdb` (checked against `tvdb_id`
    /// first, then `tmdb_id`).
    ///
    /// Used directly by Stremio's `EpisodeLibrary` so season searches skip already-owned
    /// episodes (`B-SRCH-25`). Returns an empty set when the series is unknown or when
    /// called on a movie manager.
    pub async fn present_episodes(
        &self,
        tmdb_or_tvdb: u32,
        season: u32,
    ) -> Result<HashSet<u32>, CoreError> {
        if self.kind != LibraryKind::Sonarr {
            return Ok(HashSet::new());
        }
        let series = match self
            .store
            .get_series_by_external(Some(tmdb_or_tvdb), Some(tmdb_or_tvdb))
            .await?
        {
            Some(s) => s,
            None => return Ok(HashSet::new()),
        };
        let eps = self.store.list_episodes(series.id).await?;
        Ok(eps
            .into_iter()
            .filter(|ep| ep.season_number == season && ep.has_file)
            .map(|ep| ep.episode_number)
            .collect())
    }

    /// Convenience overload querying owned episode numbers in `season` from a [`MediaRef`].
    pub async fn present_episodes_for_media(
        &self,
        media: &MediaRef,
        season: u32,
    ) -> Result<HashSet<u32>, CoreError> {
        if self.kind != LibraryKind::Sonarr {
            return Ok(HashSet::new());
        }
        let Some(series) = self
            .store
            .get_series_by_external(media.ids.tvdb, media.ids.tmdb)
            .await?
        else {
            return Ok(HashSet::new());
        };
        let eps = self.store.list_episodes(series.id).await?;
        Ok(eps
            .into_iter()
            .filter(|ep| ep.season_number == season && ep.has_file)
            .map(|ep| ep.episode_number)
            .collect())
    }

    pub(super) fn now_ms(&self) -> i64 {
        self.clock.now().millis()
    }

    pub(super) fn next_command_ticket(&self, action: &str) -> CommandTicket {
        let seq = self.cmd_seq.fetch_add(1, Ordering::Relaxed);
        CommandTicket(format!("embedded:{}:{action}:{seq}", self.kind.path()))
    }

    pub(super) fn importer_ctx(&self) -> ImporterContext {
        let snapshot = self
            .importer_tickets
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default();
        ImporterContext {
            kind: self.kind,
            store: Arc::clone(&self.store),
            files: Arc::clone(&self.files),
            clock: Arc::clone(&self.clock),
            acquisitions: self.acquisitions.clone(),
            tickets: Mutex::new(snapshot),
        }
    }

    pub(super) fn sync_importer_tickets(&self, ctx: &ImporterContext) {
        if let (Ok(src), Ok(mut dst)) = (ctx.tickets.lock(), self.importer_tickets.lock()) {
            for (k, v) in src.iter() {
                dst.insert(k.clone(), v.clone());
            }
        }
    }
}

#[async_trait]
impl LibraryManager for EmbeddedLibraryManager {
    fn kind(&self) -> LibraryKind {
        self.kind
    }

    async fn lookup(&self, media: &MediaRef) -> Result<Option<LibraryItem>, CoreError> {
        self.lookup_impl(media).await
    }

    async fn request_import(&self, placed: &PlacedFiles) -> Result<ImportTicket, CoreError> {
        let ctx = self.importer_ctx();
        let res = importer::request_import(&ctx, placed).await;
        self.sync_importer_tickets(&ctx);
        res
    }

    async fn import_status(&self, ticket: &ImportTicket) -> Result<ImportStatus, CoreError> {
        let ctx = self.importer_ctx();
        importer::import_status(&ctx, ticket).await
    }

    async fn all(&self, kind: LibraryKind) -> Result<Vec<LibraryEntry>, CoreError> {
        self.all_impl(kind).await
    }

    async fn episodes(&self, library_id: i64) -> Result<Vec<LibraryEpisode>, CoreError> {
        self.episodes_impl(library_id).await
    }

    async fn calendar(
        &self,
        from: Timestamp,
        to: Timestamp,
    ) -> Result<Vec<LibraryEntry>, CoreError> {
        self.calendar_impl(from, to).await
    }

    fn cache_ttl(&self) -> Duration {
        Duration::ZERO
    }

    async fn add(&self, media: &MediaRef, options: &AddOptions) -> Result<LibraryItem, CoreError> {
        self.add_impl(media, options).await
    }

    async fn update(
        &self,
        library_id: i64,
        patch: &LibraryPatch,
    ) -> Result<LibraryItem, CoreError> {
        self.update_impl(library_id, patch).await
    }

    async fn remove(
        &self,
        library_id: i64,
        options: &RemoveOptions,
    ) -> Result<RemoveOutcome, CoreError> {
        self.remove_impl(library_id, options).await
    }

    async fn bulk_update(&self, ids: &[i64], patch: &LibraryPatch) -> Result<usize, CoreError> {
        self.bulk_update_impl(ids, patch).await
    }

    async fn bulk_remove(
        &self,
        ids: &[i64],
        options: &RemoveOptions,
    ) -> Result<RemoveOutcome, CoreError> {
        self.bulk_remove_impl(ids, options).await
    }

    async fn set_monitored(&self, scope: &MonitorScope) -> Result<usize, CoreError> {
        self.set_monitored_impl(scope).await
    }

    async fn search(
        &self,
        media: &MediaRef,
        target: &SearchTarget,
    ) -> Result<CommandTicket, CoreError> {
        self.search_impl(media, target).await
    }

    async fn refresh(&self, library_id: i64) -> Result<CommandTicket, CoreError> {
        self.refresh_impl(library_id).await
    }

    async fn rename(&self, scope: &RenameScope) -> Result<CommandTicket, CoreError> {
        self.rename_impl(scope).await
    }

    async fn import_files(
        &self,
        library_id: i64,
        options: &ImportOptions,
    ) -> Result<Vec<ImportedFile>, CoreError> {
        self.import_files_impl(library_id, options).await
    }

    async fn remove_file(&self, library_id: i64, file_id: i64) -> Result<(), CoreError> {
        self.remove_file_impl(library_id, file_id).await
    }
}

#[async_trait]
impl LibraryAdmin for EmbeddedLibraryManager {
    fn kind(&self) -> LibraryKind {
        self.kind
    }

    async fn queue(&self) -> Result<Vec<QueueItem>, CoreError> {
        self.queue_impl().await
    }

    async fn remove_from_queue(&self, queue_id: i64) -> Result<(), CoreError> {
        self.remove_from_queue_impl(queue_id).await
    }

    async fn grab(&self, queue_id: i64) -> Result<(), CoreError> {
        self.grab_impl(queue_id).await
    }

    async fn clear_blocklist(&self) -> Result<usize, CoreError> {
        self.clear_blocklist_impl().await
    }

    async fn history(&self) -> Result<Vec<HistoryItem>, CoreError> {
        self.history_impl().await
    }

    async fn resolve_failed_import(&self, history_id: i64) -> Result<(), CoreError> {
        self.resolve_failed_import_impl(history_id).await
    }

    async fn blocklist(&self) -> Result<Vec<BlocklistItem>, CoreError> {
        self.blocklist_impl().await
    }

    async fn remove_blocklist(&self, blocklist_id: i64) -> Result<(), CoreError> {
        self.remove_blocklist_impl(blocklist_id).await
    }

    async fn missing(&self) -> Result<Vec<WantedItem>, CoreError> {
        self.missing_impl().await
    }

    async fn cutoff(&self) -> Result<Vec<WantedItem>, CoreError> {
        self.cutoff_impl().await
    }

    async fn search_missing(&self, cutoff: bool) -> Result<CommandTicket, CoreError> {
        self.search_missing_impl(cutoff).await
    }

    async fn root_folders(&self) -> Result<Vec<RootFolder>, CoreError> {
        self.root_folders_impl().await
    }

    async fn add_root_folder(&self, path: &str) -> Result<RootFolder, CoreError> {
        self.add_root_folder_impl(path).await
    }

    async fn remove_root_folder(&self, id: i64) -> Result<(), CoreError> {
        self.remove_root_folder_impl(id).await
    }

    async fn quality_profiles(&self) -> Result<Vec<QualityProfile>, CoreError> {
        self.quality_profiles_impl().await
    }

    async fn save_quality_profile(
        &self,
        profile: &QualityProfile,
    ) -> Result<QualityProfile, CoreError> {
        self.save_quality_profile_impl(profile).await
    }

    async fn delete_quality_profile(&self, id: i64) -> Result<(), CoreError> {
        self.delete_quality_profile_impl(id).await
    }

    async fn delay_profiles(&self) -> Result<Vec<DelayProfile>, CoreError> {
        self.delay_profiles_impl().await
    }

    async fn save_delay_profile(&self, profile: &DelayProfile) -> Result<DelayProfile, CoreError> {
        self.save_delay_profile_impl(profile).await
    }

    async fn delete_delay_profile(&self, id: i64) -> Result<(), CoreError> {
        self.delete_delay_profile_impl(id).await
    }

    async fn tags(&self) -> Result<Vec<Tag>, CoreError> {
        self.tags_impl().await
    }

    async fn add_tag(&self, label: &str) -> Result<Tag, CoreError> {
        self.add_tag_impl(label).await
    }

    async fn rename_tag(&self, id: i64, label: &str) -> Result<Tag, CoreError> {
        self.rename_tag_impl(id, label).await
    }

    async fn remove_tag(&self, id: i64) -> Result<(), CoreError> {
        self.remove_tag_impl(id).await
    }

    async fn collections(&self) -> Result<Vec<Collection>, CoreError> {
        self.collections_impl().await
    }

    async fn update_collection(&self, collection: &Collection) -> Result<Collection, CoreError> {
        self.update_collection_impl(collection).await
    }

    async fn bulk_update_collections(&self, ids: &[i64]) -> Result<usize, CoreError> {
        self.bulk_update_collections_impl(ids).await
    }

    async fn disk_space(&self) -> Result<Vec<DiskSpace>, CoreError> {
        self.disk_space_impl().await
    }

    async fn health(&self) -> Result<Vec<InstanceHealth>, CoreError> {
        self.health_impl().await
    }

    async fn status(&self) -> Result<InstanceStatus, CoreError> {
        self.status_impl().await
    }

    async fn tasks(&self) -> Result<Vec<ScheduledTask>, CoreError> {
        self.tasks_impl().await
    }

    async fn run_task(&self, task_name: &str) -> Result<CommandTicket, CoreError> {
        self.run_task_impl(task_name).await
    }
}

#[allow(dead_code)]
fn _assert_target_imported(_: Target) {}
