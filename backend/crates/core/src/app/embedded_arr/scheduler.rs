//! Five background Embedded \*arr automation loops and [`EmbeddedAutomationTrigger`]
//! implementation (`KR4.1`).
//!
//! 1. **`run_gates_loop` (`60 s`)**: Promotes `waiting_air_date -> wanted` when
//!    `eligible_at <= now` and promotes/grabs expired `held` delay-profile candidates.
//! 2. **`run_rss_loop` (`15 min`) + `on_catalog_synced()`**: Polls [`RssFeedPoller`],
//!    deduplicates against 7-day [`RssSeenStore`], parses unseen titles via `smart_parse`,
//!    matches wanted/cutoff-unmet movies & episodes, judges via [`super::profiles::ProfileRules`]
//!    (`FshareVip > CachedDebrid > DirectHttp > NativeTorrent`) & [`super::profiles::Blocklist`],
//!    and submits grabs; `on_catalog_synced()` runs an instant zero-network local Fshare
//!    [`CatalogIndex`] FTS5 delta sweep as soon as Fshare folder sync completes.
//! 3. **`run_wanted_loop` (`30 min`)**: Claims due `wanted_jobs` with configurable `2 s`
//!    stagger, groups `>= 3` missing aired episodes of `(series_id, season)` into a single
//!    `Target::Season` pack search before falling back to `Target::Episode`, judges via
//!    `pick_best_candidate`, records `'grabbed'` history, and submits acquisitions.
//! 4. **`run_metadata_refresh_loop` (`12 h`)**: Refreshes active movies and
//!    continuing/upcoming series via [`MetadataProvider`], syncing newly announced episodes
//!    and updated air/release dates.
//! 5. **`run_acquisition_event_loop` ([`EventBus`] `Topic::Acquisition`)**: Zero-poll
//!    failover (`Failed` -> `'failed'` history + `dedupe_key`/`info_hash` blocklist +
//!    `RetryAfterFail` reset + immediate second-best grab) and post-import trigger
//!    (`Completed` -> [`PostImportHook`] for Bazarr-lite `["vi", "en"]` + Jellyfin/Emby).

mod events;
mod gates;
pub(crate) mod judge_support;
mod ports;
mod refresh;
mod rss;
mod wanted;

#[cfg(test)]
mod tests;

pub use ports::{
    AcquisitionGrabSubmitter, AutomatedCandidate, AutomatedGrabRequest, AutomatedGrabSubmitter,
    AutomatedSearchExecutor, AutomatedSearchRequest, CatalogSyncDeltaReport, GatesTickReport,
    InMemoryRssSeenStore, LibraryRescanHook, MediaServerNotification, MediaServerNotifier,
    MetadataRefreshReport, PortSearchExecutor, PostImportContext, PostImportHook, RawRssItem,
    RssFeedPoller, RssSeenStore, RssTickReport, SubtitleAndMediaServerHook, WantedTickReport,
};

use std::{
    collections::{HashMap, HashSet},
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex, PoisonError,
    },
    time::Duration,
};

use async_trait::async_trait;

use crate::{
    app::{
        events::EventBus,
        registry::Registry,
        settings::{LibrarySettings, SettingsService},
    },
    domain::{media::MediaRef, time::Timestamp, CoreError},
    ports::{
        subtitles::SubtitleCatalogStore, AcquisitionRepo, CacheChecker, CatalogIndex, Clock,
        CommandTicket, FileOps, LibraryKind, MetadataProvider, ScheduledTask, SearchTarget,
    },
};

use super::{
    manager::EmbeddedAutomationTrigger,
    store_port::{EmbeddedCatalogStore, WantedState},
};
use judge_support::{HeldCandidatePayload, TrackedGrab};

/// Default `rss_seen` deduplication window (`7 days` in milliseconds).
pub const SEVEN_DAYS_MS: i64 = 7 * 24 * 60 * 60 * 1_000;

/// Configuration intervals, batch limits, and policies for [`EmbeddedArrScheduler`].
#[derive(Debug, Clone)]
pub struct SchedulerConfig {
    pub gates_interval: Duration,
    pub rss_interval: Duration,
    pub wanted_interval: Duration,
    pub wanted_stagger: Duration,
    pub wanted_batch_limit: usize,
    pub wanted_retry_backoff: Duration,
    pub season_pack_threshold: usize,
    pub metadata_refresh_interval: Duration,
    pub library_rescan_interval: Duration,
    pub rss_seen_retention_ms: i64,
    pub subtitle_languages: Vec<String>,
    pub auto_failover_grab: bool,
}

impl Default for SchedulerConfig {
    fn default() -> Self {
        Self {
            gates_interval: Duration::from_secs(60),
            rss_interval: Duration::from_secs(15 * 60),
            wanted_interval: Duration::from_secs(30 * 60),
            wanted_stagger: Duration::from_secs(2),
            wanted_batch_limit: 32,
            wanted_retry_backoff: Duration::from_secs(30 * 60),
            season_pack_threshold: 3,
            metadata_refresh_interval: Duration::from_secs(12 * 3_600),
            library_rescan_interval: Duration::from_secs(24 * 3_600),
            rss_seen_retention_ms: SEVEN_DAYS_MS,
            subtitle_languages: vec!["vi".to_owned(), "en".to_owned()],
            auto_failover_grab: true,
        }
    }
}

impl SchedulerConfig {
    /// Deterministic test configuration with zero stagger (`Duration::ZERO`).
    pub fn for_tests() -> Self {
        Self {
            wanted_stagger: Duration::ZERO,
            ..Self::default()
        }
    }
}

/// Transport-free coordinator driving all 5 Embedded \*arr automation loops and
/// implementing [`EmbeddedAutomationTrigger`] for on-demand library commands.
pub struct EmbeddedArrScheduler {
    pub(super) store: Arc<dyn EmbeddedCatalogStore>,
    pub(super) subtitle_store: Option<Arc<dyn SubtitleCatalogStore>>,
    pub(super) clock: Arc<dyn Clock>,
    pub(super) config: SchedulerConfig,
    pub(super) bus: Option<Arc<EventBus>>,
    pub(super) acquisitions_repo: Option<Arc<dyn AcquisitionRepo>>,
    pub(super) files: Option<Arc<dyn FileOps>>,
    pub(super) catalog_index: Option<Arc<dyn CatalogIndex>>,
    pub(super) rss_poller: Option<Arc<dyn RssFeedPoller>>,
    pub(super) rss_seen: Arc<dyn RssSeenStore>,
    pub(super) search_executor: Option<Arc<dyn AutomatedSearchExecutor>>,
    pub(super) grab_submitter: Option<Arc<dyn AutomatedGrabSubmitter>>,
    pub(super) post_import_hook: Option<Arc<dyn PostImportHook>>,
    pub(super) rescan_hook: Option<Arc<dyn LibraryRescanHook>>,
    pub(super) metadata_providers: Vec<Arc<dyn MetadataProvider>>,
    pub(super) cache_checkers: Vec<Arc<dyn CacheChecker>>,
    pub(super) registry: Option<Arc<Registry>>,
    pub(super) settings: Option<Arc<SettingsService>>,
    task_runs: Mutex<HashMap<String, i64>>,
    tracked_grabs: Mutex<HashMap<String, TrackedGrab>>,
    held_cache: Mutex<HashMap<i64, HeldCandidatePayload>>,
    handled_failures: Mutex<HashSet<String>>,
    handled_completions: Mutex<HashSet<String>>,
    cmd_seq: AtomicU64,
}

impl EmbeddedArrScheduler {
    /// Creates a new [`EmbeddedArrScheduler`] backed by `store` and `clock`.
    pub fn new(store: Arc<dyn EmbeddedCatalogStore>, clock: Arc<dyn Clock>) -> Self {
        Self {
            store,
            subtitle_store: None,
            clock,
            config: SchedulerConfig::default(),
            bus: None,
            acquisitions_repo: None,
            files: None,
            catalog_index: None,
            rss_poller: None,
            rss_seen: Arc::new(InMemoryRssSeenStore::new()),
            search_executor: None,
            grab_submitter: None,
            post_import_hook: None,
            rescan_hook: None,
            metadata_providers: Vec::new(),
            cache_checkers: Vec::new(),
            registry: None,
            settings: None,
            task_runs: Mutex::new(HashMap::new()),
            tracked_grabs: Mutex::new(HashMap::new()),
            held_cache: Mutex::new(HashMap::new()),
            handled_failures: Mutex::new(HashSet::new()),
            handled_completions: Mutex::new(HashSet::new()),
            cmd_seq: AtomicU64::new(1),
        }
    }

    pub fn with_config(mut self, config: SchedulerConfig) -> Self {
        self.config = config;
        self
    }

    pub fn with_wanted_stagger(mut self, stagger: Duration) -> Self {
        self.config.wanted_stagger = stagger;
        self
    }

    pub fn with_event_bus(mut self, bus: Arc<EventBus>) -> Self {
        self.bus = Some(bus);
        self
    }

    pub fn with_acquisitions_repo(mut self, repo: Arc<dyn AcquisitionRepo>) -> Self {
        self.acquisitions_repo = Some(repo);
        self
    }

    pub fn with_file_ops(mut self, files: Arc<dyn FileOps>) -> Self {
        self.files = Some(files);
        self
    }

    pub fn with_catalog_index(mut self, index: Arc<dyn CatalogIndex>) -> Self {
        self.catalog_index = Some(index);
        self
    }

    pub fn with_rss_poller(mut self, poller: Arc<dyn RssFeedPoller>) -> Self {
        self.rss_poller = Some(poller);
        self
    }

    pub fn with_rss_seen_store(mut self, seen: Arc<dyn RssSeenStore>) -> Self {
        self.rss_seen = seen;
        self
    }

    pub fn with_search_executor(mut self, executor: Arc<dyn AutomatedSearchExecutor>) -> Self {
        self.search_executor = Some(executor);
        self
    }

    pub fn with_grab_submitter(mut self, submitter: Arc<dyn AutomatedGrabSubmitter>) -> Self {
        self.grab_submitter = Some(submitter);
        self
    }

    pub fn with_post_import_hook(mut self, hook: Arc<dyn PostImportHook>) -> Self {
        self.post_import_hook = Some(hook);
        self
    }

    pub fn with_rescan_hook(mut self, hook: Arc<dyn LibraryRescanHook>) -> Self {
        self.rescan_hook = Some(hook);
        self
    }

    pub fn with_subtitle_store(mut self, subtitle_store: Arc<dyn SubtitleCatalogStore>) -> Self {
        self.subtitle_store = Some(subtitle_store);
        self
    }

    pub fn with_metadata_provider(mut self, provider: Arc<dyn MetadataProvider>) -> Self {
        self.metadata_providers.push(provider);
        self
    }

    pub fn with_metadata_providers(mut self, providers: Vec<Arc<dyn MetadataProvider>>) -> Self {
        self.metadata_providers = providers;
        self
    }

    pub fn with_cache_checker(mut self, checker: Arc<dyn CacheChecker>) -> Self {
        self.cache_checkers.push(checker);
        self
    }

    pub fn with_registry(mut self, registry: Arc<Registry>) -> Self {
        self.registry = Some(registry);
        self
    }

    pub fn with_settings(mut self, settings: Arc<SettingsService>) -> Self {
        self.settings = Some(settings);
        self
    }

    /// Returns `true` when automatic background grabbing is enabled.
    ///
    /// When wired with [`SettingsService`] (production), reads
    /// [`LibrarySettings::auto_grab_enabled`] (default `false`). When omitted
    /// in isolated unit tests, returns `true` so direct tick tests execute.
    pub(super) async fn is_auto_grab_enabled(&self) -> bool {
        let Some(settings) = &self.settings else {
            return true;
        };
        settings
            .get::<LibrarySettings>()
            .await
            .map(|cfg| cfg.auto_grab_enabled)
            .unwrap_or(false)
    }

    pub fn config(&self) -> &SchedulerConfig {
        &self.config
    }

    pub(super) fn now_ms(&self) -> i64 {
        self.clock.now().millis()
    }

    pub(super) fn next_ticket(&self, kind: LibraryKind, action: &str) -> CommandTicket {
        let seq = self.cmd_seq.fetch_add(1, Ordering::Relaxed);
        CommandTicket(format!("embedded:{}:{action}:{seq}", kind.path()))
    }

    pub(super) fn record_task_execution(&self, canonical_name: &str, now_ms: i64) {
        let mut guard = self
            .task_runs
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        guard.insert(canonical_name.to_owned(), now_ms);
        if canonical_name == "air_date_gates" || canonical_name == "release_gates" {
            guard.insert("air_date_gates".to_owned(), now_ms);
            guard.insert("release_gates".to_owned(), now_ms);
        }
    }

    /// Snapshot of all 5 scheduled tasks with live `last_execution` and `next_execution` timestamps.
    pub fn tasks(&self) -> Vec<ScheduledTask> {
        let now_ms = self.now_ms();
        let runs = self
            .task_runs
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        self.task_definitions()
            .into_iter()
            .map(|(name, label, period_ms)| {
                let last_ms = runs.get(name).copied();
                let next_ms = last_ms
                    .map(|l| l.saturating_add(period_ms))
                    .unwrap_or_else(|| now_ms.saturating_add(period_ms));
                ScheduledTask {
                    name: name.to_owned(),
                    interval: Some(label.to_owned()),
                    last_execution: last_ms.map(Timestamp),
                    next_execution: Some(Timestamp(next_ms)),
                }
            })
            .collect()
    }

    /// Queries the [`ScheduledTask`] status for one task name (accepting `"release_gates"` as `"air_date_gates"`).
    pub fn task_schedule(&self, task_name: &str) -> Option<ScheduledTask> {
        let canonical = match task_name.trim() {
            "release_gates" => "air_date_gates",
            other => other,
        };
        self.tasks().into_iter().find(|t| t.name == canonical)
    }

    fn task_definitions(&self) -> [(&'static str, &'static str, i64); 5] {
        [
            (
                "rss_sync",
                "15 minutes",
                duration_to_ms(self.config.rss_interval),
            ),
            (
                "wanted_search",
                "30 minutes",
                duration_to_ms(self.config.wanted_interval),
            ),
            (
                "air_date_gates",
                "1 minute",
                duration_to_ms(self.config.gates_interval),
            ),
            (
                "metadata_refresh",
                "12 hours",
                duration_to_ms(self.config.metadata_refresh_interval),
            ),
            (
                "library_rescan",
                "24 hours",
                duration_to_ms(self.config.library_rescan_interval),
            ),
        ]
    }

    /// Executes one named scheduled task on demand across `kind` (or both kinds when `None`).
    pub async fn run_named_task(
        &self,
        kind: Option<LibraryKind>,
        task_name: &str,
    ) -> Result<CommandTicket, CoreError> {
        let trimmed = task_name.trim();
        let ticket_kind = kind.unwrap_or(LibraryKind::Radarr);
        match trimmed {
            "rss_sync" => {
                self.tick_rss().await?;
            }
            "wanted_search" => {
                self.tick_wanted_for_kind(kind).await?;
            }
            "air_date_gates" | "release_gates" => {
                self.tick_gates().await?;
            }
            "metadata_refresh" => {
                self.tick_metadata_refresh_for_kind(kind).await?;
            }
            "library_rescan" => {
                self.tick_library_rescan_for_kind(kind).await?;
            }
            _ => {
                return Err(CoreError::invalid(format!(
                    "Task '{trimmed}' is not a valid embedded scheduled task."
                )));
            }
        }
        Ok(self.next_ticket(ticket_kind, trimmed))
    }

    pub(super) fn all_metadata_providers(&self) -> Vec<Arc<dyn MetadataProvider>> {
        let mut out = self.metadata_providers.clone();
        if let Some(reg) = &self.registry {
            out.extend(reg.metadata_providers());
        }
        out
    }

    pub(super) fn all_cache_checkers(&self) -> Vec<Arc<dyn CacheChecker>> {
        let mut out = self.cache_checkers.clone();
        if let Some(reg) = &self.registry {
            out.extend(reg.cache_checkers());
        }
        out
    }

    pub(super) fn effective_search_executor(&self) -> Option<Arc<dyn AutomatedSearchExecutor>> {
        if let Some(exec) = &self.search_executor {
            return Some(Arc::clone(exec));
        }
        if self.catalog_index.is_none() && self.registry.is_none() {
            return None;
        }
        let mut built = PortSearchExecutor::new().with_cache_checkers(self.cache_checkers.clone());
        if let Some(idx) = &self.catalog_index {
            built = built.with_catalog_index(Arc::clone(idx));
        }
        if let Some(reg) = &self.registry {
            built = built.with_registry(Arc::clone(reg));
        }
        Some(Arc::new(built))
    }

    fn record_tracked_grab(&self, acq_id: &str, grab: TrackedGrab) {
        self.tracked_grabs
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(acq_id.to_owned(), grab);
        self.handled_failures
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(acq_id);
    }

    fn get_tracked_grab(&self, acq_id: &str) -> Option<TrackedGrab> {
        self.tracked_grabs
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(acq_id)
            .cloned()
    }

    pub(super) fn clear_failure_dedupe(&self, acq_id: &str) {
        self.handled_failures
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(acq_id);
    }

    pub(super) fn claim_failure_once(&self, acq_id: &str) -> bool {
        self.handled_failures
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(acq_id.to_owned())
    }

    pub(super) fn claim_completion_once(&self, acq_id: &str) -> bool {
        self.handled_completions
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(acq_id.to_owned())
    }

    fn cache_held_payload(&self, job_id: i64, payload: HeldCandidatePayload) {
        self.held_cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(job_id, payload);
    }

    fn take_cached_held_payload(&self, job_id: i64) -> Option<HeldCandidatePayload> {
        self.held_cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&job_id)
    }
}

#[async_trait]
impl EmbeddedAutomationTrigger for EmbeddedArrScheduler {
    async fn trigger_search(
        &self,
        kind: LibraryKind,
        library_id: i64,
        media: &MediaRef,
        target: &SearchTarget,
    ) -> Result<CommandTicket, CoreError> {
        self.search_specific_target(kind, library_id, media, target)
            .await?;
        Ok(self.next_ticket(kind, "search"))
    }

    async fn trigger_search_missing(
        &self,
        kind: LibraryKind,
        cutoff: bool,
    ) -> Result<CommandTicket, CoreError> {
        self.search_missing_now(kind, cutoff).await?;
        let action = if cutoff {
            "search_cutoff"
        } else {
            "search_missing"
        };
        Ok(self.next_ticket(kind, action))
    }

    async fn trigger_task(
        &self,
        kind: LibraryKind,
        task_name: &str,
    ) -> Result<CommandTicket, CoreError> {
        self.run_named_task(Some(kind), task_name).await
    }

    async fn trigger_grab_held(
        &self,
        _kind: LibraryKind,
        wanted_job_id: i64,
    ) -> Result<(), CoreError> {
        let Some(job) = self.store.get_wanted_job(wanted_job_id).await? else {
            return Ok(());
        };
        let payload_opt = job
            .held_candidate_json
            .as_deref()
            .and_then(|raw| serde_json::from_str::<HeldCandidatePayload>(raw).ok())
            .or_else(|| self.take_cached_held_payload(wanted_job_id));
        if let Some(payload) = payload_opt {
            // `EmbeddedLibraryManager::grab_impl` already set state=Grabbed and wrote history.
            let append_history = job.state != WantedState::Grabbed;
            let _ = self
                .submit_held_payload(&payload, &job, append_history, self.now_ms())
                .await?;
        }
        Ok(())
    }

    fn scheduled_tasks(&self) -> Option<Vec<ScheduledTask>> {
        Some(self.tasks())
    }
}

fn duration_to_ms(dur: Duration) -> i64 {
    i64::try_from(dur.as_millis()).unwrap_or(i64::MAX)
}
