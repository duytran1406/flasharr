//! Embedded Lite \*arr core engine (Radarr-lite & Sonarr-lite).

pub mod importer;
pub mod manager;
pub mod naming;
pub mod profiles;
pub mod scanner;
pub mod store_port;

pub use manager::{
    DiskSpaceProbe, EmbeddedAutomationTrigger, EmbeddedLibraryManager, EmbeddedLibraryParts,
};
pub use store_port::{
    is_cutoff_met, quality_rung_score, CatalogBlocklistEntry, CatalogCollection,
    CatalogDelayProfile, CatalogEpisode, CatalogFile, CatalogHistoryEntry, CatalogMediaKind,
    CatalogMovie, CatalogQualityProfile, CatalogRootFolder, CatalogSeason, CatalogSeries,
    CatalogTag, EmbeddedCatalogStore, FakeEmbeddedCatalogStore, FileSwapOutcome, HistoryEventType,
    WantedJob, WantedReason, WantedState, WantedTargetKind,
};
