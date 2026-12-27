//! Embedded Lite \*arr core engine (Radarr-lite & Sonarr-lite).

pub mod collections;
pub mod importer;
pub mod manager;
pub mod naming;
pub mod profiles;
pub mod reconcile;
pub mod scanner;
pub mod scheduler;
pub mod store_port;
mod store_port_fake;

pub use manager::{
    expected_episode_relative_path, expected_movie_relative_path, DiskSpaceProbe,
    EmbeddedAutomationTrigger, EmbeddedLibraryManager, EmbeddedLibraryParts,
};
pub use reconcile::{
    collect_occupied_file_paths, reconcile_library_paths, reconcile_movie_files,
    reconcile_series_files, ReconcileReport,
};
pub use scheduler::{
    AcquisitionGrabSubmitter, AutomatedCandidate, AutomatedGrabRequest, AutomatedGrabSubmitter,
    AutomatedSearchExecutor, AutomatedSearchRequest, CatalogSyncDeltaReport, EmbeddedArrScheduler,
    GatesTickReport, InMemoryRssSeenStore, LibraryRescanHook, MediaServerNotification,
    MediaServerNotifier, MetadataRefreshReport, PortSearchExecutor, PostImportContext,
    PostImportHook, RawRssItem, RssFeedPoller, RssSeenStore, RssTickReport, SchedulerConfig,
    SubtitleAndMediaServerHook, WantedTickReport,
};
pub use store_port::{
    is_cutoff_met, quality_rung_score, real_external_id, CatalogBlocklistEntry, CatalogCollection,
    CatalogDelayProfile, CatalogEpisode, CatalogFile, CatalogHistoryEntry, CatalogMediaKind,
    CatalogMovie, CatalogQualityProfile, CatalogRootFolder, CatalogSeason, CatalogSeries,
    CatalogTag, EmbeddedCatalogStore, FakeEmbeddedCatalogStore, FileSwapOutcome, HistoryEventType,
    WantedJob, WantedReason, WantedState, WantedTargetKind, SYNTHETIC_EXTERNAL_ID_MAX,
    SYNTHETIC_EXTERNAL_ID_MIN,
};
