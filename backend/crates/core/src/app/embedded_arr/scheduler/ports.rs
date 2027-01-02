//! Transport-free port traits, tick report models, and pure-core adapters for
//! [`super::EmbeddedArrScheduler`].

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
        acquisition::{AcquisitionService, CreateOutcome, NewAcquisition},
        embedded_arr::{profiles::SourceTier, store_port::CatalogFile},
        registry::Registry,
        search::{candidate_from_raw, candidate_from_raw_for_source, group::parse_release, SearchIntent},
        subtitles::{EnsureSubtitlesOptions, SubtitleService},
    },
    domain::{
        acquisition::Origin,
        ids::{AcquisitionId, CandidateId, ProviderId, SourceId},
        info_hash::InfoHash,
        locator::Locator,
        media::{MediaRef, Target},
        release::{normalize_vietnamese, CacheState, ReleaseCandidate},
        CoreError,
    },
    ports::{CacheChecker, CatalogIndex, CatalogQuery, LibraryKind, RawCandidate, SearchSource},
};

/// Maximum characters allowed by [`AcquisitionService::create`] on an acquisition title.
const MAX_ACQ_TITLE_CHARS: usize = 200;

/// Maximum local `CatalogIndex` FTS5 hits inspected per automated search query.
const LOCAL_CATALOG_LIMIT: u32 = 200;

/// Per-source timeout applied by [`PortSearchExecutor`] when fanning out to search sources.
const SOURCE_SEARCH_TIMEOUT: Duration = Duration::from_secs(20);

/// Media file extensions accepted when converting local `CatalogIndex` entries into candidates.
const MEDIA_EXTENSIONS: &[&str] = &[
    "mkv", "mp4", "avi", "mov", "wmv", "flv", "webm", "m4v", "mpg", "mpeg", "m2ts", "vob", "3gp",
    "ogv", "divx", "rmvb",
];

/// Executable or script extensions rejected when inspecting local `CatalogIndex` entries.
const UNSAFE_EXTENSIONS: &[&str] = &[
    "apk", "bat", "cmd", "com", "dmg", "exe", "jar", "js", "msi", "pkg", "ps1", "scr", "vbs",
];

/// One raw release entry returned by an active Torznab, Newznab, Anime, or Public tracker RSS feed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawRssItem {
    pub source_id: String,
    pub guid: String,
    pub title: String,
    pub locator: Locator,
    pub size_bytes: Option<u64>,
    pub seeders: Option<u32>,
    pub info_hash: Option<InfoHash>,
    pub published_at_ms: Option<i64>,
    pub imdb_id: Option<String>,
    pub tmdb_id: Option<u32>,
    pub tvdb_id: Option<u32>,
    pub origin_label: Option<String>,
}

impl RawRssItem {
    /// Creates a new [`RawRssItem`] with required identity and locator fields.
    pub fn new(
        source_id: impl Into<String>,
        guid: impl Into<String>,
        title: impl Into<String>,
        locator: Locator,
    ) -> Self {
        let info_hash = locator.info_hash().cloned();
        Self {
            source_id: source_id.into(),
            guid: guid.into(),
            title: title.into(),
            locator,
            size_bytes: None,
            seeders: None,
            info_hash,
            published_at_ms: None,
            imdb_id: None,
            tmdb_id: None,
            tvdb_id: None,
            origin_label: None,
        }
    }

    pub fn with_size_bytes(mut self, bytes: u64) -> Self {
        self.size_bytes = Some(bytes);
        self
    }

    pub fn with_seeders(mut self, seeders: u32) -> Self {
        self.seeders = Some(seeders);
        self
    }

    pub fn with_info_hash(mut self, hash: InfoHash) -> Self {
        self.info_hash = Some(hash);
        self
    }

    pub fn with_tmdb_id(mut self, tmdb_id: u32) -> Self {
        self.tmdb_id = Some(tmdb_id);
        self
    }

    pub fn with_tvdb_id(mut self, tvdb_id: u32) -> Self {
        self.tvdb_id = Some(tvdb_id);
        self
    }

    pub fn with_imdb_id(mut self, imdb_id: impl Into<String>) -> Self {
        self.imdb_id = Some(imdb_id.into());
        self
    }

    /// Stable deduplication GUID, falling back to `locator.dedupe_key()` when `guid` is blank.
    pub fn effective_guid(&self) -> String {
        let trimmed = self.guid.trim();
        if trimmed.is_empty() {
            self.locator.dedupe_key()
        } else {
            trimmed.to_owned()
        }
    }
}

/// Polls active Torznab, Newznab, Anime, and Public tracker RSS feed extensions.
#[async_trait]
pub trait RssFeedPoller: Send + Sync {
    async fn poll_feeds(&self) -> Result<Vec<RawRssItem>, CoreError>;
}

/// Persistence port for the 7-day `rss_seen` deduplication window (`0006_embedded_arr.sql`).
#[async_trait]
pub trait RssSeenStore: Send + Sync {
    async fn is_seen(&self, source_id: &str, guid: &str) -> Result<bool, CoreError>;

    async fn mark_seen(
        &self,
        source_id: &str,
        guid: &str,
        seen_at_ms: i64,
    ) -> Result<bool, CoreError>;

    async fn prune_older_than(&self, cutoff_ms: i64) -> Result<usize, CoreError>;
}

/// Default in-memory [`RssSeenStore`] supporting 7-day age pruning.
#[derive(Debug, Default)]
pub struct InMemoryRssSeenStore {
    entries: Mutex<HashMap<(String, String), i64>>,
}

impl InMemoryRssSeenStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[async_trait]
impl RssSeenStore for InMemoryRssSeenStore {
    async fn is_seen(&self, source_id: &str, guid: &str) -> Result<bool, CoreError> {
        let guard = self.entries.lock().unwrap_or_else(PoisonError::into_inner);
        Ok(guard.contains_key(&(source_id.to_owned(), guid.to_owned())))
    }

    async fn mark_seen(
        &self,
        source_id: &str,
        guid: &str,
        seen_at_ms: i64,
    ) -> Result<bool, CoreError> {
        let mut guard = self.entries.lock().unwrap_or_else(PoisonError::into_inner);
        let key = (source_id.to_owned(), guid.to_owned());
        if guard.contains_key(&key) {
            return Ok(false);
        }
        guard.insert(key, seen_at_ms);
        Ok(true)
    }

    async fn prune_older_than(&self, cutoff_ms: i64) -> Result<usize, CoreError> {
        let mut guard = self.entries.lock().unwrap_or_else(PoisonError::into_inner);
        let before = guard.len();
        guard.retain(|_, &mut seen_at| seen_at >= cutoff_ms);
        Ok(before.saturating_sub(guard.len()))
    }
}

/// Query passed to [`AutomatedSearchExecutor`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutomatedSearchRequest {
    pub media: MediaRef,
    pub target: Target,
    pub aliases: Vec<String>,
    /// When `true`, restricts execution strictly to zero-network local Fshare `CatalogIndex` FTS5.
    pub local_catalog_only: bool,
}

/// One candidate returned by [`AutomatedSearchExecutor`], classified into its [`SourceTier`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutomatedCandidate {
    pub candidate: ReleaseCandidate,
    pub source_tier: SourceTier,
}

impl AutomatedCandidate {
    /// Wraps a [`ReleaseCandidate`] and classifies its [`SourceTier`].
    pub fn from_release_candidate(candidate: ReleaseCandidate) -> Self {
        let source_tier = SourceTier::from_candidate(&candidate);
        Self {
            candidate,
            source_tier,
        }
    }

    /// Wraps a [`ReleaseCandidate`] with an explicit [`SourceTier`], synchronizing `cache`
    /// when `CachedDebrid` is requested on a torrent locator so `pick_best_candidate` agrees.
    pub fn with_tier(mut candidate: ReleaseCandidate, source_tier: SourceTier) -> Self {
        if source_tier == SourceTier::CachedDebrid
            && matches!(candidate.locator, Locator::Torrent { .. })
            && !matches!(candidate.cache, CacheState::Cached { .. })
        {
            if let Ok(provider) = ProviderId::new("debrid-cache") {
                candidate.cache = CacheState::Cached { provider };
            }
        }
        Self {
            candidate,
            source_tier,
        }
    }

    /// Convenience constructor building a parsed [`ReleaseCandidate`] + [`SourceTier`].
    pub fn build(
        id: &str,
        source: &str,
        release_name: &str,
        locator: Locator,
        size_bytes: Option<u64>,
        seeders: Option<u32>,
        cache: CacheState,
    ) -> Result<Self, CoreError> {
        let info_hash = locator.info_hash().cloned();
        let candidate = ReleaseCandidate {
            id: CandidateId::new(id)?,
            source: SourceId::new(source)?,
            release: parse_release(release_name, size_bytes),
            locator,
            info_hash,
            seeders,
            cache,
            files: Vec::new(),
        };
        Ok(Self::from_release_candidate(candidate))
    }
}

/// Searches `SearchSource`s, local `CatalogIndex` FTS5, and debrid `CacheChecker`s
/// for a `MediaRef` & `Target`, returning candidates tagged with [`SourceTier`].
#[async_trait]
pub trait AutomatedSearchExecutor: Send + Sync {
    async fn search(
        &self,
        request: &AutomatedSearchRequest,
    ) -> Result<Vec<AutomatedCandidate>, CoreError>;
}

/// Pure-core [`AutomatedSearchExecutor`] combining local Fshare [`CatalogIndex`] FTS5,
/// static and [`Registry`]-backed [`SearchSource`]s, and debrid [`CacheChecker`]s.
pub struct PortSearchExecutor {
    catalog: Option<Arc<dyn CatalogIndex>>,
    catalog_source_id: SourceId,
    sources: Vec<Arc<dyn SearchSource>>,
    caches: Vec<Arc<dyn CacheChecker>>,
    registry: Option<Arc<Registry>>,
    seq: AtomicU64,
}

impl Default for PortSearchExecutor {
    fn default() -> Self {
        Self::new()
    }
}

impl PortSearchExecutor {
    pub fn new() -> Self {
        let catalog_source_id =
            SourceId::new("fshare-catalog").unwrap_or_else(|_| unreachable_fallback_source());
        Self {
            catalog: None,
            catalog_source_id,
            sources: Vec::new(),
            caches: Vec::new(),
            registry: None,
            seq: AtomicU64::new(1),
        }
    }

    pub fn with_catalog_index(mut self, index: Arc<dyn CatalogIndex>) -> Self {
        self.catalog = Some(index);
        self
    }

    pub fn with_sources(mut self, sources: Vec<Arc<dyn SearchSource>>) -> Self {
        self.sources = sources;
        self
    }

    pub fn with_cache_checkers(mut self, caches: Vec<Arc<dyn CacheChecker>>) -> Self {
        self.caches = caches;
        self
    }

    pub fn with_registry(mut self, registry: Arc<Registry>) -> Self {
        self.registry = Some(registry);
        self
    }

    fn next_candidate_id(&self) -> Result<CandidateId, CoreError> {
        let n = self.seq.fetch_add(1, Ordering::Relaxed);
        CandidateId::new(format!("auto-cand-{n}"))
    }

    fn all_sources(&self) -> Vec<Arc<dyn SearchSource>> {
        let mut out = self.sources.clone();
        if let Some(reg) = &self.registry {
            out.extend(reg.search_sources());
        }
        out
    }

    fn all_caches(&self) -> Vec<Arc<dyn CacheChecker>> {
        let mut out = self.caches.clone();
        if let Some(reg) = &self.registry {
            out.extend(reg.cache_checkers());
        }
        out
    }

    async fn search_local_catalog(
        &self,
        index: &dyn CatalogIndex,
        request: &AutomatedSearchRequest,
        intent: &SearchIntent,
    ) -> Result<Vec<ReleaseCandidate>, CoreError> {
        let variants = build_catalog_query_variants(request);
        let (season, episode) = target_season_episode(&request.target);
        let mut seen_items = HashSet::new();
        let mut out = Vec::new();

        for text in variants {
            if out.len() >= LOCAL_CATALOG_LIMIT as usize {
                break;
            }
            let remaining = LOCAL_CATALOG_LIMIT.saturating_sub(out.len() as u32);
            let hits = index
                .search(&CatalogQuery {
                    text,
                    kind: None,
                    year: request.media.year,
                    season,
                    episode,
                    limit: remaining,
                })
                .await?;
            for hit in hits {
                let item = hit.item;
                if item.is_folder
                    || !seen_items.insert((item.source_id.clone(), item.source_item_id.clone()))
                    || !is_valid_catalog_filename(&item.name)
                {
                    continue;
                }
                let raw = RawCandidate {
                    name: item.name,
                    file_name: None,
                    size_bytes: item.size_bytes,
                    locator: item.locator,
                    info_hash: None,
                    seeders: None,
                    origin_label: None,
                    cache_hint: None,
                    files: Vec::new(),
                };
                if let Some(cand) = candidate_from_raw(
                    &raw,
                    &self.catalog_source_id,
                    self.next_candidate_id()?,
                    intent,
                ) {
                    out.push(cand);
                }
            }
        }
        Ok(out)
    }

    async fn search_remote_sources(
        &self,
        intent: &SearchIntent,
        skip_fshare_catalog: bool,
    ) -> Result<Vec<ReleaseCandidate>, CoreError> {
        let mut out = Vec::new();
        for source in self.all_sources() {
            let sid = source.id();
            if skip_fshare_catalog && sid == self.catalog_source_id {
                continue;
            }
            let caps = source.capabilities();
            let Some(query) = intent.query_for(&caps) else {
                continue;
            };
            let raw_list =
                match tokio::time::timeout(SOURCE_SEARCH_TIMEOUT, source.search(&query)).await {
                    Ok(Ok(items)) => items,
                    Ok(Err(err)) => {
                        tracing::debug!(source = %sid, %err, "automated search source failed");
                        continue;
                    }
                    Err(_) => {
                        tracing::debug!(source = %sid, "automated search source timed out");
                        continue;
                    }
                };
            for raw in raw_list {
                if let Some(cand) = candidate_from_raw_for_source(
                    &raw,
                    &sid,
                    self.next_candidate_id()?,
                    intent,
                    Some(query.target),
                    caps.needs_external_ids,
                ) {
                    out.push(cand);
                }
            }
        }
        Ok(out)
    }

    async fn enrich_debrid_cache(&self, candidates: &mut [ReleaseCandidate]) {
        let checkers = self.all_caches();
        if checkers.is_empty() {
            return;
        }
        let mut hashes: Vec<InfoHash> = Vec::new();
        for cand in candidates.iter() {
            let hash_opt = cand
                .info_hash
                .clone()
                .or_else(|| cand.locator.info_hash().cloned());
            if let Some(h) = hash_opt {
                if !hashes.contains(&h) {
                    hashes.push(h);
                }
            }
        }
        if hashes.is_empty() {
            return;
        }
        let cached_map = query_cache_checkers(&checkers, &hashes).await;
        for cand in candidates.iter_mut() {
            let hash_opt = cand.info_hash.as_ref().or_else(|| cand.locator.info_hash());
            if let Some(provider) = hash_opt.and_then(|h| cached_map.get(h)) {
                cand.cache = CacheState::Cached {
                    provider: provider.clone(),
                };
            }
        }
    }
}

#[async_trait]
impl AutomatedSearchExecutor for PortSearchExecutor {
    async fn search(
        &self,
        request: &AutomatedSearchRequest,
    ) -> Result<Vec<AutomatedCandidate>, CoreError> {
        let intent = SearchIntent::from_media(
            request.media.clone(),
            request.target,
            request.aliases.clone(),
        );
        let mut candidates = Vec::new();
        if let Some(index) = &self.catalog {
            candidates.extend(
                self.search_local_catalog(index.as_ref(), request, &intent)
                    .await?,
            );
        }
        if !request.local_catalog_only {
            let remote = self
                .search_remote_sources(&intent, self.catalog.is_some())
                .await?;
            candidates.extend(remote);
            self.enrich_debrid_cache(&mut candidates).await;
        }
        Ok(candidates
            .into_iter()
            .map(AutomatedCandidate::from_release_candidate)
            .collect())
    }
}

/// Queries all configured [`CacheChecker`]s in `max_batch()` chunks and returns `InfoHash -> ProviderId`.
pub(super) async fn query_cache_checkers(
    checkers: &[Arc<dyn CacheChecker>],
    hashes: &[InfoHash],
) -> HashMap<InfoHash, ProviderId> {
    let mut cached = HashMap::new();
    for checker in checkers {
        let batch_size = checker.max_batch().max(1);
        for chunk in hashes.chunks(batch_size) {
            if let Ok(statuses) = checker.check(chunk).await {
                let pid = checker.id();
                for st in statuses {
                    if st.cached {
                        cached.entry(st.hash).or_insert_with(|| pid.clone());
                    }
                }
            }
        }
    }
    cached
}

fn build_catalog_query_variants(request: &AutomatedSearchRequest) -> Vec<String> {
    let mut out = Vec::new();
    let mut push = |raw: String| {
        let trimmed = raw.trim().to_owned();
        if !trimmed.is_empty()
            && !out
                .iter()
                .any(|existing: &String| existing.eq_ignore_ascii_case(&trimmed))
        {
            out.push(trimmed);
        }
    };
    let title = request.media.title.trim();
    if let Target::Episode { season, episode } = request.target {
        push(format!("{title} S{season:02}E{episode:02}"));
    }
    push(title.to_owned());
    push(normalize_vietnamese(title));
    for alias in &request.aliases {
        push(alias.clone());
        push(normalize_vietnamese(alias));
    }
    out
}

fn target_season_episode(target: &Target) -> (Option<u32>, Option<u32>) {
    match *target {
        Target::Movie => (None, None),
        Target::Season { season } => (Some(season), None),
        Target::Episode { season, episode } => (Some(season), Some(episode)),
    }
}

pub(super) fn is_valid_catalog_filename(name: &str) -> bool {
    let Some((_, ext_raw)) = name.rsplit_once('.') else {
        return true;
    };
    let ext = ext_raw.to_ascii_lowercase();
    !UNSAFE_EXTENSIONS.contains(&ext.as_str()) && MEDIA_EXTENSIONS.contains(&ext.as_str())
}

fn unreachable_fallback_source() -> SourceId {
    // `"fshare"` is a constant valid ASCII slug so `SourceId::new` always succeeds.
    match SourceId::new("fshare") {
        Ok(id) => id,
        Err(_) => unreachable_source_slug(),
    }
}

fn unreachable_source_slug() -> SourceId {
    // Only reachable if `SourceId` rules changed; `"a"` is always a 1-char lowercase slug.
    if let Ok(id) = SourceId::new("a") {
        return id;
    }
    loop {
        std::hint::spin_loop();
    }
}

/// Grab submission payload sent to [`AutomatedGrabSubmitter`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutomatedGrabRequest {
    pub kind: LibraryKind,
    pub release_title: String,
    pub locator: Locator,
    pub media: MediaRef,
    pub target: Target,
    pub source_id: SourceId,
    pub source_tier: SourceTier,
    pub cache_hint: Option<ProviderId>,
    pub quality_name: String,
    pub total_score: i64,
}

/// Submits a chosen candidate `Locator` + `MediaRef` + `Target` to the acquisition engine.
#[async_trait]
pub trait AutomatedGrabSubmitter: Send + Sync {
    async fn submit_grab(&self, request: &AutomatedGrabRequest)
        -> Result<AcquisitionId, CoreError>;
}

/// Pure-core [`AutomatedGrabSubmitter`] forwarding directly into [`AcquisitionService::create`].
pub struct AcquisitionGrabSubmitter {
    acquisitions: Arc<AcquisitionService>,
}

impl AcquisitionGrabSubmitter {
    pub fn new(acquisitions: Arc<AcquisitionService>) -> Self {
        Self { acquisitions }
    }
}

#[async_trait]
impl AutomatedGrabSubmitter for AcquisitionGrabSubmitter {
    async fn submit_grab(
        &self,
        request: &AutomatedGrabRequest,
    ) -> Result<AcquisitionId, CoreError> {
        let origin = match request.kind {
            LibraryKind::Radarr => Origin::Radarr,
            LibraryKind::Sonarr => Origin::Sonarr,
        };
        let clean_title: String = request
            .release_title
            .trim()
            .chars()
            .take(MAX_ACQ_TITLE_CHARS)
            .collect();
        let (batch_id, batch_name) =
            crate::app::acquisition::labels::canonical_title_batch(&request.media, None)
                .map_or((None, None), |(id, name)| (Some(id), Some(name)));
        let outcome = self
            .acquisitions
            .create(NewAcquisition {
                locator: request.locator.clone(),
                origin,
                title: (!clean_title.is_empty()).then_some(clean_title),
                media: Some(request.media.clone()),
                target: Some(request.target),
                cache_hint: request.cache_hint.clone(),
                batch_id,
                batch_name,
                initial_files: Vec::new(),
                selected_files: Vec::new(),
            })
            .await?;
        match outcome {
            CreateOutcome::Created(acq) | CreateOutcome::Duplicate(acq) => Ok(acq.id),
        }
    }
}

/// Summary passed to [`PostImportHook`] once an embedded import completes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PostImportContext {
    pub acquisition_id: AcquisitionId,
    pub files: Vec<CatalogFile>,
    pub languages: Vec<String>,
    pub was_upgrade: bool,
}

/// Invoked after `EmbeddedLibraryManager::request_import` completes and the acquisition
/// reaches `Completed`, triggering Bazarr-lite subtitles (`["vi", "en"]`) and Jellyfin/Emby updates.
#[async_trait]
pub trait PostImportHook: Send + Sync {
    async fn on_imported(&self, ctx: &PostImportContext) -> Result<(), CoreError>;
}

/// Transport-free media server update event for Jellyfin / Emby notification adapters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaServerNotification {
    pub path: String,
    pub is_series: bool,
    pub is_upgrade_replacement: bool,
}

/// Transport-free downstream media server notifier port (Jellyfin / Emby).
#[async_trait]
pub trait MediaServerNotifier: Send + Sync {
    async fn notify_imported(&self, updates: &[MediaServerNotification]) -> Result<(), CoreError>;
}

/// Built-in pure-core [`PostImportHook`] driving [`SubtitleService::ensure_subtitles_for_file`]
/// for `["vi", "en"]` followed by an optional [`MediaServerNotifier`].
pub struct SubtitleAndMediaServerHook {
    subtitles: Option<Arc<SubtitleService>>,
    media_server: Option<Arc<dyn MediaServerNotifier>>,
}

impl SubtitleAndMediaServerHook {
    pub fn new(
        subtitles: Option<Arc<SubtitleService>>,
        media_server: Option<Arc<dyn MediaServerNotifier>>,
    ) -> Self {
        Self {
            subtitles,
            media_server,
        }
    }
}

#[async_trait]
impl PostImportHook for SubtitleAndMediaServerHook {
    async fn on_imported(&self, ctx: &PostImportContext) -> Result<(), CoreError> {
        if let Some(sub_svc) = &self.subtitles {
            let opts = EnsureSubtitlesOptions {
                languages: ctx.languages.clone(),
                include_hearing_impaired: false,
                force: false,
                probe_override: None,
            };
            for file in &ctx.files {
                if let Err(err) = sub_svc.ensure_subtitles_for_file(file.id, &opts).await {
                    tracing::warn!(file_id = file.id, %err, "post-import subtitle ensure failed");
                }
            }
        }
        if let Some(notifier) = &self.media_server {
            let updates: Vec<MediaServerNotification> = ctx
                .files
                .iter()
                .map(|f| MediaServerNotification {
                    path: f.absolute_path.clone(),
                    is_series: f.series_id.is_some(),
                    is_upgrade_replacement: ctx.was_upgrade,
                })
                .collect();
            if !updates.is_empty() {
                notifier.notify_imported(&updates).await?;
            }
        }
        Ok(())
    }
}

/// Optional callback hook invoked for `run_task("library_rescan")`.
#[async_trait]
pub trait LibraryRescanHook: Send + Sync {
    async fn rescan(&self, kind: Option<LibraryKind>) -> Result<usize, CoreError>;
}

/// Outcome of one [`super::EmbeddedArrScheduler::tick_gates`] pass.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GatesTickReport {
    pub promoted_air_date: usize,
    pub promoted_held: usize,
    pub grabbed_held: usize,
}

/// Outcome of one [`super::EmbeddedArrScheduler::tick_rss`] pass.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RssTickReport {
    pub pruned_seen: usize,
    pub polled_items: usize,
    pub skipped_seen: usize,
    pub matched_candidates: usize,
    pub grabbed: usize,
    pub held: usize,
}

/// Outcome of [`super::EmbeddedArrScheduler::on_catalog_synced`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CatalogSyncDeltaReport {
    pub inspected_targets: usize,
    pub grabbed: usize,
    pub held: usize,
}

/// Outcome of one [`super::EmbeddedArrScheduler::tick_wanted`] pass.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct WantedTickReport {
    pub claimed_jobs: usize,
    pub season_pack_searches: usize,
    pub episode_or_movie_searches: usize,
    pub grabbed: usize,
    pub held: usize,
    pub rescheduled: usize,
}

/// Outcome of one [`super::EmbeddedArrScheduler::tick_metadata_refresh`] pass.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MetadataRefreshReport {
    pub refreshed_movies: usize,
    pub refreshed_series: usize,
    pub synced_episodes: usize,
}
