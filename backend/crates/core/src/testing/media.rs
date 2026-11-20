//! Fakes for metadata providers, library managers and health checks.

use async_trait::async_trait;

use crate::{
    domain::time::Timestamp,
    domain::{
        media::{ExternalIds, MediaKind, MediaRef},
        CoreError,
    },
    ports::{
        AddOptions, BlocklistItem, Collection, CommandTicket, DelayProfile, DiscoverQuery,
        DiskSpace, HistoryItem, ImportOptions, ImportStatus, ImportTicket, ImportedFile,
        InstanceHealth, InstanceStatus, LibraryAdmin, LibraryEntry, LibraryEpisode, LibraryItem,
        LibraryKind, LibraryManager, LibraryPatch, MediaDetails, MediaSummary, MetadataProvider,
        MonitorScope, Page, PlacedFiles, ProviderHealth, ProviderStatus, QualityProfile, QueueItem,
        RemoveOptions, RemoveOutcome, RenameScope, RootFolder, ScheduledTask, SearchTarget,
        SeasonDetails, Tag, WantedItem,
    },
};

use super::script::{Recorder, Script};

/// A metadata provider. Unscripted: `details` is `NotFound`, `discover` returns
/// an empty page, `resolve_ids` returns the ids it was given, `season_details`
/// is `Unavailable`.
#[derive(Default)]
pub struct FakeMetadataProvider {
    pub details: Script<Result<MediaDetails, CoreError>>,
    pub pages: Script<Result<Page<MediaSummary>, CoreError>>,
    pub resolved: Script<Result<ExternalIds, CoreError>>,
    pub seasons: Script<Result<SeasonDetails, CoreError>>,
    pub details_calls: Recorder<MediaRef>,
    pub discover_calls: Recorder<DiscoverQuery>,
    pub resolve_calls: Recorder<(MediaKind, ExternalIds)>,
    pub season_calls: Recorder<(MediaRef, u32)>,
}

impl FakeMetadataProvider {
    pub fn new() -> Self {
        Self::default()
    }
}

#[async_trait]
impl MetadataProvider for FakeMetadataProvider {
    async fn details(&self, media: &MediaRef) -> Result<MediaDetails, CoreError> {
        self.details_calls.record(media.clone());
        self.details
            .next()
            .unwrap_or_else(|| Err(CoreError::not_found("fake: no details scripted")))
    }

    async fn discover(&self, query: &DiscoverQuery) -> Result<Page<MediaSummary>, CoreError> {
        self.discover_calls.record(query.clone());
        self.pages.next().unwrap_or_else(|| {
            Ok(Page {
                items: Vec::new(),
                page: query.page,
                total_pages: 0,
                header: None,
            })
        })
    }

    async fn resolve_ids(
        &self,
        kind: MediaKind,
        ids: &ExternalIds,
    ) -> Result<ExternalIds, CoreError> {
        self.resolve_calls.record((kind, ids.clone()));
        self.resolved.next().unwrap_or_else(|| Ok(ids.clone()))
    }

    async fn season_details(
        &self,
        media: &MediaRef,
        season: u32,
    ) -> Result<SeasonDetails, CoreError> {
        self.season_calls.record((media.clone(), season));
        self.seasons.next().unwrap_or_else(|| {
            Err(CoreError::unavailable(
                "fake: no season details scripted",
            ))
        })
    }
}

/// A library manager. Unscripted: `lookup` answers "not in the library",
/// `request_import` returns a ticket named after the acquisition, and
/// `import_status` is `Pending`. Write methods are scriptable and record
/// their calls.
pub struct FakeLibraryManager {
    kind: LibraryKind,
    /// What `all` answers; unset means an empty library.
    pub entries: Script<Result<Vec<LibraryEntry>, CoreError>>,
    /// What `episodes` answers; unset means the series has none.
    pub episode_list: Script<Result<Vec<LibraryEpisode>, CoreError>>,
    /// What `calendar` answers; unset means nothing airs.
    pub calendar_items: Script<Result<Vec<LibraryEntry>, CoreError>>,
    /// The TTL `cache_ttl` reports.
    pub ttl: std::time::Duration,
    pub lookups: Script<Result<Option<LibraryItem>, CoreError>>,
    pub imports: Script<Result<ImportTicket, CoreError>>,
    pub statuses: Script<Result<ImportStatus, CoreError>>,
    pub lookup_calls: Recorder<MediaRef>,
    pub import_calls: Recorder<PlacedFiles>,
    pub status_calls: Recorder<ImportTicket>,
    pub all_calls: Recorder<LibraryKind>,
    pub episode_calls: Recorder<i64>,
    pub calendar_calls: Recorder<(Timestamp, Timestamp)>,
    // --- M7-8 write scripts -----------------------------------------------
    pub adds: Script<Result<LibraryItem, CoreError>>,
    pub updates: Script<Result<LibraryItem, CoreError>>,
    pub removes: Script<Result<RemoveOutcome, CoreError>>,
    pub bulk_updates: Script<Result<usize, CoreError>>,
    pub bulk_removes: Script<Result<RemoveOutcome, CoreError>>,
    pub monitor_sets: Script<Result<usize, CoreError>>,
    pub searches: Script<Result<CommandTicket, CoreError>>,
    pub refreshes: Script<Result<CommandTicket, CoreError>>,
    pub renames: Script<Result<CommandTicket, CoreError>>,
    pub file_imports: Script<Result<Vec<ImportedFile>, CoreError>>,
    pub file_removes: Script<Result<(), CoreError>>,
    pub add_calls: Recorder<(MediaRef, AddOptions)>,
    pub update_calls: Recorder<(i64, LibraryPatch)>,
    pub remove_calls: Recorder<(i64, RemoveOptions)>,
    pub bulk_update_calls: Recorder<(Vec<i64>, LibraryPatch)>,
    pub bulk_remove_calls: Recorder<(Vec<i64>, RemoveOptions)>,
    pub monitor_calls: Recorder<MonitorScope>,
    pub search_calls: Recorder<(MediaRef, SearchTarget)>,
    pub refresh_calls: Recorder<i64>,
    pub rename_calls: Recorder<RenameScope>,
    pub import_files_calls: Recorder<(i64, ImportOptions)>,
    pub remove_file_calls: Recorder<(i64, i64)>,
}

impl FakeLibraryManager {
    pub fn new(kind: LibraryKind) -> Self {
        Self {
            kind,
            entries: Script::new(),
            episode_list: Script::new(),
            calendar_items: Script::new(),
            ttl: std::time::Duration::from_secs(60),
            lookups: Script::new(),
            imports: Script::new(),
            statuses: Script::new(),
            lookup_calls: Recorder::new(),
            import_calls: Recorder::new(),
            status_calls: Recorder::new(),
            all_calls: Recorder::new(),
            episode_calls: Recorder::new(),
            calendar_calls: Recorder::new(),
            adds: Script::new(),
            updates: Script::new(),
            removes: Script::new(),
            bulk_updates: Script::new(),
            bulk_removes: Script::new(),
            monitor_sets: Script::new(),
            searches: Script::new(),
            refreshes: Script::new(),
            renames: Script::new(),
            file_imports: Script::new(),
            file_removes: Script::new(),
            add_calls: Recorder::new(),
            update_calls: Recorder::new(),
            remove_calls: Recorder::new(),
            bulk_update_calls: Recorder::new(),
            bulk_remove_calls: Recorder::new(),
            monitor_calls: Recorder::new(),
            search_calls: Recorder::new(),
            refresh_calls: Recorder::new(),
            rename_calls: Recorder::new(),
            import_files_calls: Recorder::new(),
            remove_file_calls: Recorder::new(),
        }
    }
}

#[async_trait]
impl LibraryManager for FakeLibraryManager {
    fn kind(&self) -> LibraryKind {
        self.kind
    }

    async fn lookup(&self, media: &MediaRef) -> Result<Option<LibraryItem>, CoreError> {
        self.lookup_calls.record(media.clone());
        self.lookups.next().unwrap_or(Ok(None))
    }

    async fn request_import(&self, placed: &PlacedFiles) -> Result<ImportTicket, CoreError> {
        self.import_calls.record(placed.clone());
        let default = || Ok(ImportTicket(format!("ticket-{}", placed.acquisition)));
        self.imports.next().unwrap_or_else(default)
    }

    async fn import_status(&self, ticket: &ImportTicket) -> Result<ImportStatus, CoreError> {
        self.status_calls.record(ticket.clone());
        self.statuses.next().unwrap_or(Ok(ImportStatus::Pending))
    }

    async fn all(&self, kind: LibraryKind) -> Result<Vec<LibraryEntry>, CoreError> {
        self.all_calls.record(kind);
        if kind != self.kind {
            return Err(CoreError::invalid(
                "the library manager was asked for the wrong kind",
            ));
        }
        self.entries.next().unwrap_or_else(|| Ok(Vec::new()))
    }

    async fn episodes(&self, library_id: i64) -> Result<Vec<LibraryEpisode>, CoreError> {
        self.episode_calls.record(library_id);
        self.episode_list.next().unwrap_or_else(|| Ok(Vec::new()))
    }

    async fn calendar(
        &self,
        from: Timestamp,
        to: Timestamp,
    ) -> Result<Vec<LibraryEntry>, CoreError> {
        self.calendar_calls.record((from, to));
        self.calendar_items.next().unwrap_or_else(|| Ok(Vec::new()))
    }

    fn cache_ttl(&self) -> std::time::Duration {
        self.ttl
    }

    // --- Per-title writes (M7-8) -------------------------------------------

    async fn add(&self, media: &MediaRef, options: &AddOptions) -> Result<LibraryItem, CoreError> {
        self.add_calls.record((media.clone(), options.clone()));
        self.adds.next().unwrap_or_else(|| {
            Ok(LibraryItem {
                library_id: 1,
                monitored: options.monitored.unwrap_or(true),
                has_file: false,
                path: None,
                quality_profile: None,
                delay_profile: None,
                tags: options.tags.clone(),
                root_folder_path: None,
                size_on_disk: None,
                status: None,
                genres: Vec::new(),
                rating: None,
                poster: None,
                tmdb_id: None,
                tvdb_id: None,
                collection: None,
            })
        })
    }

    async fn update(
        &self,
        library_id: i64,
        patch: &LibraryPatch,
    ) -> Result<LibraryItem, CoreError> {
        self.update_calls.record((library_id, patch.clone()));
        self.updates.next().unwrap_or_else(|| {
            Ok(LibraryItem {
                library_id,
                monitored: patch.monitored.unwrap_or(false),
                has_file: false,
                path: None,
                quality_profile: None,
                delay_profile: None,
                tags: patch.tags.clone().unwrap_or_default(),
                root_folder_path: None,
                size_on_disk: None,
                status: None,
                genres: Vec::new(),
                rating: None,
                poster: None,
                tmdb_id: None,
                tvdb_id: None,
                collection: None,
            })
        })
    }

    async fn remove(
        &self,
        library_id: i64,
        options: &RemoveOptions,
    ) -> Result<RemoveOutcome, CoreError> {
        self.remove_calls.record((library_id, options.clone()));
        self.removes
            .next()
            .unwrap_or(Ok(RemoveOutcome { files_removed: 0 }))
    }

    async fn bulk_update(&self, ids: &[i64], patch: &LibraryPatch) -> Result<usize, CoreError> {
        self.bulk_update_calls.record((ids.to_vec(), patch.clone()));
        self.bulk_updates.next().unwrap_or(Ok(ids.len()))
    }

    async fn bulk_remove(
        &self,
        ids: &[i64],
        options: &RemoveOptions,
    ) -> Result<RemoveOutcome, CoreError> {
        self.bulk_remove_calls
            .record((ids.to_vec(), options.clone()));
        self.bulk_removes
            .next()
            .unwrap_or(Ok(RemoveOutcome { files_removed: 0 }))
    }

    async fn set_monitored(&self, scope: &MonitorScope) -> Result<usize, CoreError> {
        self.monitor_calls.record(scope.clone());
        self.monitor_sets.next().unwrap_or(Ok(1))
    }

    async fn search(
        &self,
        media: &MediaRef,
        target: &SearchTarget,
    ) -> Result<CommandTicket, CoreError> {
        self.search_calls.record((media.clone(), target.clone()));
        self.searches
            .next()
            .unwrap_or(Ok(CommandTicket("cmd-1".into())))
    }

    async fn refresh(&self, library_id: i64) -> Result<CommandTicket, CoreError> {
        self.refresh_calls.record(library_id);
        self.refreshes
            .next()
            .unwrap_or(Ok(CommandTicket("cmd-1".into())))
    }

    async fn rename(&self, scope: &RenameScope) -> Result<CommandTicket, CoreError> {
        self.rename_calls.record(scope.clone());
        self.renames
            .next()
            .unwrap_or(Ok(CommandTicket("cmd-1".into())))
    }

    async fn import_files(
        &self,
        library_id: i64,
        options: &ImportOptions,
    ) -> Result<Vec<ImportedFile>, CoreError> {
        self.import_files_calls
            .record((library_id, options.clone()));
        self.file_imports.next().unwrap_or(Ok(Vec::new()))
    }

    async fn remove_file(&self, library_id: i64, file_id: i64) -> Result<(), CoreError> {
        self.remove_file_calls.record((library_id, file_id));
        self.file_removes.next().unwrap_or(Ok(()))
    }
}

/// An instance-level admin fake (M7-8). Every method is scriptable; unscripted
/// reads return empty lists and unscripted writes succeed with a default.
pub struct FakeLibraryAdmin {
    kind: LibraryKind,
    pub queues: Script<Result<Vec<QueueItem>, CoreError>>,
    pub queue_removes: Script<Result<(), CoreError>>,
    pub grabs: Script<Result<(), CoreError>>,
    pub blocklist_clears: Script<Result<usize, CoreError>>,
    pub histories: Script<Result<Vec<HistoryItem>, CoreError>>,
    pub failed_resolves: Script<Result<(), CoreError>>,
    pub blocklists: Script<Result<Vec<BlocklistItem>, CoreError>>,
    pub blocklist_removes: Script<Result<(), CoreError>>,
    pub missings: Script<Result<Vec<WantedItem>, CoreError>>,
    pub cutoffs: Script<Result<Vec<WantedItem>, CoreError>>,
    pub missing_searches: Script<Result<CommandTicket, CoreError>>,
    pub root_folder_lists: Script<Result<Vec<RootFolder>, CoreError>>,
    pub root_folder_adds: Script<Result<RootFolder, CoreError>>,
    pub root_folder_removes: Script<Result<(), CoreError>>,
    pub quality_profile_lists: Script<Result<Vec<QualityProfile>, CoreError>>,
    pub quality_profile_saves: Script<Result<QualityProfile, CoreError>>,
    pub quality_profile_deletes: Script<Result<(), CoreError>>,
    pub delay_profile_lists: Script<Result<Vec<DelayProfile>, CoreError>>,
    pub delay_profile_saves: Script<Result<DelayProfile, CoreError>>,
    pub delay_profile_deletes: Script<Result<(), CoreError>>,
    pub tag_lists: Script<Result<Vec<Tag>, CoreError>>,
    pub tag_adds: Script<Result<Tag, CoreError>>,
    pub tag_renames: Script<Result<Tag, CoreError>>,
    pub tag_removes: Script<Result<(), CoreError>>,
    pub collection_lists: Script<Result<Vec<Collection>, CoreError>>,
    pub collection_updates: Script<Result<Collection, CoreError>>,
    pub collection_bulk_updates: Script<Result<usize, CoreError>>,
    pub disk_spaces: Script<Result<Vec<DiskSpace>, CoreError>>,
    pub healths: Script<Result<Vec<InstanceHealth>, CoreError>>,
    pub statuses: Script<Result<InstanceStatus, CoreError>>,
    pub task_lists: Script<Result<Vec<ScheduledTask>, CoreError>>,
    pub task_runs: Script<Result<CommandTicket, CoreError>>,
}

impl FakeLibraryAdmin {
    pub fn new(kind: LibraryKind) -> Self {
        Self {
            kind,
            queues: Script::new(),
            queue_removes: Script::new(),
            grabs: Script::new(),
            blocklist_clears: Script::new(),
            histories: Script::new(),
            failed_resolves: Script::new(),
            blocklists: Script::new(),
            blocklist_removes: Script::new(),
            missings: Script::new(),
            cutoffs: Script::new(),
            missing_searches: Script::new(),
            root_folder_lists: Script::new(),
            root_folder_adds: Script::new(),
            root_folder_removes: Script::new(),
            quality_profile_lists: Script::new(),
            quality_profile_saves: Script::new(),
            quality_profile_deletes: Script::new(),
            delay_profile_lists: Script::new(),
            delay_profile_saves: Script::new(),
            delay_profile_deletes: Script::new(),
            tag_lists: Script::new(),
            tag_adds: Script::new(),
            tag_renames: Script::new(),
            tag_removes: Script::new(),
            collection_lists: Script::new(),
            collection_updates: Script::new(),
            collection_bulk_updates: Script::new(),
            disk_spaces: Script::new(),
            healths: Script::new(),
            statuses: Script::new(),
            task_lists: Script::new(),
            task_runs: Script::new(),
        }
    }
}

#[async_trait]
impl LibraryAdmin for FakeLibraryAdmin {
    fn kind(&self) -> LibraryKind {
        self.kind
    }

    async fn queue(&self) -> Result<Vec<QueueItem>, CoreError> {
        self.queues.next().unwrap_or(Ok(Vec::new()))
    }

    async fn remove_from_queue(&self, _queue_id: i64) -> Result<(), CoreError> {
        self.queue_removes.next().unwrap_or(Ok(()))
    }

    async fn grab(&self, _queue_id: i64) -> Result<(), CoreError> {
        self.grabs.next().unwrap_or(Ok(()))
    }

    async fn clear_blocklist(&self) -> Result<usize, CoreError> {
        self.blocklist_clears.next().unwrap_or(Ok(0))
    }

    async fn history(&self) -> Result<Vec<HistoryItem>, CoreError> {
        self.histories.next().unwrap_or(Ok(Vec::new()))
    }

    async fn resolve_failed_import(&self, _history_id: i64) -> Result<(), CoreError> {
        self.failed_resolves.next().unwrap_or(Ok(()))
    }

    async fn blocklist(&self) -> Result<Vec<BlocklistItem>, CoreError> {
        self.blocklists.next().unwrap_or(Ok(Vec::new()))
    }

    async fn remove_blocklist(&self, _blocklist_id: i64) -> Result<(), CoreError> {
        self.blocklist_removes.next().unwrap_or(Ok(()))
    }

    async fn missing(&self) -> Result<Vec<WantedItem>, CoreError> {
        self.missings.next().unwrap_or(Ok(Vec::new()))
    }

    async fn cutoff(&self) -> Result<Vec<WantedItem>, CoreError> {
        self.cutoffs.next().unwrap_or(Ok(Vec::new()))
    }

    async fn search_missing(&self, _cutoff: bool) -> Result<CommandTicket, CoreError> {
        self.missing_searches
            .next()
            .unwrap_or(Ok(CommandTicket("cmd-1".into())))
    }

    async fn root_folders(&self) -> Result<Vec<RootFolder>, CoreError> {
        self.root_folder_lists.next().unwrap_or(Ok(Vec::new()))
    }

    async fn add_root_folder(&self, path: &str) -> Result<RootFolder, CoreError> {
        self.root_folder_adds.next().unwrap_or(Ok(RootFolder {
            id: 1,
            path: path.to_owned(),
            free_space: None,
        }))
    }

    async fn remove_root_folder(&self, _id: i64) -> Result<(), CoreError> {
        self.root_folder_removes.next().unwrap_or(Ok(()))
    }

    async fn quality_profiles(&self) -> Result<Vec<QualityProfile>, CoreError> {
        self.quality_profile_lists.next().unwrap_or(Ok(Vec::new()))
    }

    async fn save_quality_profile(
        &self,
        profile: &QualityProfile,
    ) -> Result<QualityProfile, CoreError> {
        self.quality_profile_saves
            .next()
            .unwrap_or(Ok(profile.clone()))
    }

    async fn delete_quality_profile(&self, _id: i64) -> Result<(), CoreError> {
        self.quality_profile_deletes.next().unwrap_or(Ok(()))
    }

    async fn delay_profiles(&self) -> Result<Vec<DelayProfile>, CoreError> {
        self.delay_profile_lists.next().unwrap_or(Ok(Vec::new()))
    }

    async fn save_delay_profile(&self, profile: &DelayProfile) -> Result<DelayProfile, CoreError> {
        self.delay_profile_saves
            .next()
            .unwrap_or(Ok(profile.clone()))
    }

    async fn delete_delay_profile(&self, _id: i64) -> Result<(), CoreError> {
        self.delay_profile_deletes.next().unwrap_or(Ok(()))
    }

    async fn tags(&self) -> Result<Vec<Tag>, CoreError> {
        self.tag_lists.next().unwrap_or(Ok(Vec::new()))
    }

    async fn add_tag(&self, label: &str) -> Result<Tag, CoreError> {
        self.tag_adds.next().unwrap_or(Ok(Tag {
            id: 1,
            label: label.to_owned(),
        }))
    }

    async fn rename_tag(&self, id: i64, label: &str) -> Result<Tag, CoreError> {
        self.tag_renames.next().unwrap_or(Ok(Tag {
            id,
            label: label.to_owned(),
        }))
    }

    async fn remove_tag(&self, _id: i64) -> Result<(), CoreError> {
        self.tag_removes.next().unwrap_or(Ok(()))
    }

    async fn collections(&self) -> Result<Vec<Collection>, CoreError> {
        self.collection_lists.next().unwrap_or(Ok(Vec::new()))
    }

    async fn update_collection(&self, collection: &Collection) -> Result<Collection, CoreError> {
        self.collection_updates
            .next()
            .unwrap_or(Ok(collection.clone()))
    }

    async fn bulk_update_collections(&self, ids: &[i64]) -> Result<usize, CoreError> {
        self.collection_bulk_updates.next().unwrap_or(Ok(ids.len()))
    }

    async fn disk_space(&self) -> Result<Vec<DiskSpace>, CoreError> {
        self.disk_spaces.next().unwrap_or(Ok(Vec::new()))
    }

    async fn health(&self) -> Result<Vec<InstanceHealth>, CoreError> {
        self.healths.next().unwrap_or(Ok(Vec::new()))
    }

    async fn status(&self) -> Result<InstanceStatus, CoreError> {
        self.statuses.next().unwrap_or(Ok(InstanceStatus {
            version: "4.0.0".into(),
            build_time: None,
            os: None,
            branch: None,
        }))
    }

    async fn tasks(&self) -> Result<Vec<ScheduledTask>, CoreError> {
        self.task_lists.next().unwrap_or(Ok(Vec::new()))
    }

    async fn run_task(&self, _task_name: &str) -> Result<CommandTicket, CoreError> {
        self.task_runs
            .next()
            .unwrap_or(Ok(CommandTicket("cmd-1".into())))
    }
}

/// A health check. Unscripted checks are healthy.
#[derive(Default)]
pub struct FakeProviderHealth {
    pub statuses: Script<ProviderStatus>,
    pub calls: Recorder<()>,
}

impl FakeProviderHealth {
    pub fn new() -> Self {
        Self::default()
    }
}

#[async_trait]
impl ProviderHealth for FakeProviderHealth {
    async fn check(&self) -> ProviderStatus {
        self.calls.record(());
        self.statuses.next().unwrap_or_else(|| ProviderStatus {
            healthy: true,
            message: "ok".into(),
            latency_ms: Some(1),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{ids::AcquisitionId, media::Target, ErrorClass};

    fn movie() -> MediaRef {
        let ids = ExternalIds {
            tmdb: Some(27205),
            tvdb: None,
            imdb: None,
        };
        MediaRef {
            kind: MediaKind::Movie,
            ids,
            title: "Inception".into(),
            year: Some(2010),
        }
    }

    #[tokio::test]
    async fn metadata_defaults_and_scripts() {
        let provider = FakeMetadataProvider::new();
        let error = provider.details(&movie()).await.unwrap_err();
        assert_eq!(error.class(), &ErrorClass::NotFound);

        let query = DiscoverQuery {
            kind: MediaKind::Movie,
            list: "trending".into(),
            genre_ids: Vec::new(),
            year: None,
            query: None,
            source_id: None,
            page: 3,
        };
        assert_eq!(provider.discover(&query).await.unwrap().page, 3);

        let ids = movie().ids;
        assert_eq!(
            provider.resolve_ids(MediaKind::Movie, &ids).await.unwrap(),
            ids
        );
        let richer = ExternalIds {
            imdb: Some("tt1375666".into()),
            ..ids.clone()
        };
        provider.resolved.push(Ok(richer.clone()));
        assert_eq!(
            provider.resolve_ids(MediaKind::Movie, &ids).await.unwrap(),
            richer
        );

        assert_eq!(provider.details_calls.count(), 1);
        assert_eq!(provider.discover_calls.last().unwrap(), query);
        assert_eq!(provider.resolve_calls.count(), 2);
    }

    #[tokio::test]
    async fn library_manager_defaults_and_scripts() {
        let library = FakeLibraryManager::new(LibraryKind::Radarr);
        assert_eq!(library.kind(), LibraryKind::Radarr);
        assert_eq!(library.lookup(&movie()).await.unwrap(), None);
        library.lookups.push(Err(CoreError::transient("timeout")));
        assert!(
            library.lookup(&movie()).await.is_err(),
            "a failure is an error, never None"
        );

        let placed = PlacedFiles {
            acquisition: AcquisitionId::new("a1").unwrap(),
            media: movie(),
            target: Target::Movie,
            paths: vec!["/movies/Inception (2010)/Inception.mkv".into()],
        };
        let ticket = library.request_import(&placed).await.unwrap();
        assert_eq!(ticket, ImportTicket("ticket-a1".into()));
        assert_eq!(
            library.import_status(&ticket).await.unwrap(),
            ImportStatus::Pending
        );
        library.statuses.push(Ok(ImportStatus::Imported));
        assert_eq!(
            library.import_status(&ticket).await.unwrap(),
            ImportStatus::Imported
        );
        assert_eq!(library.import_calls.last().unwrap(), placed);
        assert_eq!(library.status_calls.count(), 2);
    }

    #[tokio::test]
    async fn health_defaults_to_healthy_and_scripts_failures() {
        let health = FakeProviderHealth::new();
        assert!(health.check().await.healthy);
        health.statuses.push(ProviderStatus {
            healthy: false,
            message: "wrong password".into(),
            latency_ms: None,
        });
        assert!(!health.check().await.healthy);
        assert_eq!(health.calls.count(), 2);
    }
}
