//! Ports: the traits adapters implement and application services depend on.
//!
//! Frozen in task M1-2 (`docs/refactor/adr/0008-ports.md`). After that, changing a
//! method signature needs a new decision record. Adding a field to a data struct
//! defined here does not.
//!
//! Common contract for every async method unless its doc says otherwise:
//! - It may wait on the network or disk, but must not block the thread.
//! - Dropping the future cancels the work; no detached task keeps running.
//! - Errors use the classes of [`crate::domain::ErrorClass`]: `Unavailable` means
//!   "this way cannot work now, try another", `Auth` means credentials are wrong.
//! - Messages never contain secrets.

pub mod alerts;
pub mod api_key;
pub mod cache;
pub mod catalog;
pub mod client;
pub mod clock;
pub mod files;
pub mod health;
pub mod library;
pub mod metadata;
pub mod metadata_cache;
pub mod repos;
pub mod resolver;
pub mod search;
pub mod secrets;
pub mod subtitles;

pub use alerts::{ALERT_NOTIFIER_EXTENSION, AlertEvent, AlertKind, AlertNotifier, AlertTriggers};
pub use api_key::{KeySource, Keyed, ProcessKeyProvider, key_from_env};
pub use cache::{CacheChecker, CacheStatus};
pub use catalog::{CatalogHit, CatalogIndex, CatalogItem, CatalogQuery};
pub use client::{
    ClientCommand, ClientEvent, ClientEventStream, ClientFileSnapshot, ClientItem, ClientItemState,
    ClientJob, ClientRef, DownloadClient, JobPayload,
};
pub use clock::{Clock, IdGenerator};
pub use files::{FileOps, LinkKind};
pub use health::{ProviderHealth, ProviderStatus};
pub use library::{
    AddOptions, BlocklistItem, Collection, CollectionRef, CommandTicket, DelayProfile, DiskSpace,
    HistoryItem, ImportOptions, ImportStatus, ImportTicket, ImportedFile, InstanceHealth,
    InstanceStatus, LibraryAdmin, LibraryEntry, LibraryEpisode, LibraryItem, LibraryKind,
    LibraryManager, LibraryPatch, MonitorScope, PlacedFiles, QualityProfile, QueueItem,
    RemoveOptions, RemoveOutcome, RenameScope, RootFolder, ScheduledTask, SearchTarget, Tag,
    WantedItem,
};
pub use metadata::{
    CharacterArtwork, CreditEntry, CreditRole, DiscoverQuery, EpisodeInfo, MediaCredits,
    MediaDetails, MediaSummary, MetadataProvider, Page, PageHeader, SeasonDetails, SeasonInfo,
    TrailerVideo,
};
pub use metadata_cache::MetadataCache;
pub use repos::{
    AcquisitionFilter, AcquisitionRepo, NewUser, PageRequest, PluginInstanceRecord,
    PluginInstanceRepo, SaveOutcome, SessionRecord, SessionRepo, SettingsRepo, UserRecord,
    UserRepo, UserRole,
};
pub use resolver::{DirectLink, DirectLinkKind, LinkResolver, ResolveOutcome};
pub use search::{RawCandidate, SearchCaps, SearchQuery, SearchSource};
pub use secrets::{Secret, SecretStore};
pub use subtitles::{
    CatalogSubtitleRecord, DEFAULT_SUBTITLE_LANGUAGES, InMemorySubtitleCatalogStore,
    SUBTITLE_PROVIDER_EXTENSION, SidecarWriter, StagingSidecarWriter, SubtitleCandidate,
    SubtitleCatalogStore, SubtitleLang, SubtitlePayload, SubtitleProvider, SubtitleQuery,
    canonical_subtitle_lang, normalize_subtitle_format, normalize_subtitle_lang,
    normalize_subtitle_languages,
};

pub mod youtube;
