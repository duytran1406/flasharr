//! Core implementation of [`SourceLookupService`].
//!
//! - Separate from Acquisition Smart Search so ADR-0014 stays intact.
//! - Provides per-key request coalescing, short-TTL descriptor caching,
//!   mode-aware fan-out deadlines (`Fast` soft-grace vs `Full`), and ephemeral
//!   opaque `materialize_id` / `refresh_handle` token issuance.

use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use tokio::{sync::Mutex as AsyncMutex, task::JoinSet};

use crate::{
    app::registry::Registry,
    domain::{
        ids::ProviderId,
        locator::{Locator, StreamFormat, StreamHeader},
        media::{ExternalIds, MediaRef, Target},
        release::{smart_parse, CacheState},
        source_contract::{
            IpAffinity, MaterializeRequest, MaterializedSource, SourceDescriptor, SourceLookupMode,
            SourceLookupQuery, SourceLookupResponse, SourceTier,
        },
        CoreError,
    },
    ports::{CacheChecker, IdGenerator, RawCandidate, ResolveOutcome, SearchQuery, SearchSource},
};

use super::{EgressInfoProvider, LocalSourceProvider};

/// Descriptor cache lifetime for repeated lookups.
pub const LOOKUP_CACHE_TTL: Duration = Duration::from_secs(120);
/// Maximum cached lookup keys before oldest entries are evicted.
const MAX_CACHE_ENTRIES: usize = 512;
/// Lifetime of ephemeral materialize / refresh handles.
pub const MATERIALIZE_TTL: Duration = Duration::from_secs(30 * 60);
/// Maximum ephemeral materialize entries retained in memory.
const MAX_MATERIALIZE_ENTRIES: usize = 2048;

const FAST_SOFT_GRACE: Duration = Duration::from_millis(900);
const FAST_HARD_CAP: Duration = Duration::from_secs(7);
const FULL_HARD_CAP: Duration = Duration::from_secs(20);

#[derive(Clone)]
struct CachedLookup {
    response: SourceLookupResponse,
    stored_at: Instant,
}

#[derive(Clone)]
struct MaterializeEntry {
    locator: Locator,
    tier: SourceTier,
    provider: String,
    ip_bound: bool,
    expires_at: Instant,
    refresh_handle: String,
}

/// Resolves, ranks, caches, and materializes media sources across local and remote plugins.
pub struct SourceLookupService {
    registry: Arc<Registry>,
    local: Arc<dyn LocalSourceProvider>,
    egress: Arc<dyn EgressInfoProvider>,
    ids: Arc<dyn IdGenerator>,
    cache: Mutex<HashMap<String, CachedLookup>>,
    inflight: Mutex<HashMap<String, Arc<AsyncMutex<()>>>>,
    handles: Mutex<HashMap<String, MaterializeEntry>>,
}

impl SourceLookupService {
    /// Constructs a new [`SourceLookupService`].
    pub fn new(
        registry: Arc<Registry>,
        local: Arc<dyn LocalSourceProvider>,
        egress: Arc<dyn EgressInfoProvider>,
        ids: Arc<dyn IdGenerator>,
    ) -> Self {
        Self {
            registry,
            local,
            egress,
            ids,
            cache: Mutex::new(HashMap::new()),
            inflight: Mutex::new(HashMap::new()),
            handles: Mutex::new(HashMap::new()),
        }
    }

    /// Resolves ranked local and remote sources with coalescing and short-TTL caching.
    pub async fn lookup(
        &self,
        query: SourceLookupQuery,
    ) -> Result<SourceLookupResponse, CoreError> {
        let key = query.cache_key();
        if let Some(hit) = self.get_cached(&key) {
            return Ok(hit);
        }

        let lock = self.coalesce_lock(&key);
        let _guard = lock.lock().await;
        if let Some(hit) = self.get_cached(&key) {
            return Ok(hit);
        }

        let response = self.lookup_uncached(&query).await;
        self.put_cached(key.clone(), response.clone());
        self.release_coalesce_lock(&key);
        Ok(response)
    }

    /// Exchanges a `materialize_id` or `refresh_handle` for a fresh playback URL.
    pub async fn materialize(
        &self,
        req: MaterializeRequest,
    ) -> Result<MaterializedSource, CoreError> {
        let lookup_id = req
            .materialize_id
            .as_deref()
            .or(req.refresh_handle.as_deref())
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .ok_or_else(|| {
                CoreError::invalid("Either materialize_id or refresh_handle is required.")
            })?;

        let entry = self.take_valid_entry(lookup_id).ok_or_else(|| {
            CoreError::not_found("Source handle is unknown or has expired; call lookup again.")
        })?;

        let egress_tag = self.egress.egress_tag();
        match &entry.locator {
            Locator::Stream {
                url,
                format,
                is_hls,
                is_dash,
                required_headers,
                ip_bound,
                ..
            } => Ok(MaterializedSource {
                url: url.clone(),
                format: *format,
                is_hls: *is_hls,
                is_dash: *is_dash,
                required_headers: required_headers.clone(),
                expires_at_unix: Some(unix_now().saturating_add(MATERIALIZE_TTL.as_secs())),
                ip_bound: *ip_bound,
                egress_tag,
                refresh_handle: entry.refresh_handle,
            }),
            other => {
                self.materialize_via_resolver(&entry, other, egress_tag)
                    .await
            }
        }
    }

    async fn materialize_via_resolver(
        &self,
        entry: &MaterializeEntry,
        locator: &Locator,
        egress_tag: String,
    ) -> Result<MaterializedSource, CoreError> {
        let resolver = self
            .registry
            .link_resolvers()
            .into_iter()
            .find(|r| r.handles(locator))
            .ok_or_else(|| {
                CoreError::unavailable(format!(
                    "No enabled resolver can materialize source from '{}'.",
                    entry.provider
                ))
            })?;

        let links = match resolver.resolve(locator).await? {
            ResolveOutcome::Ready(items) => items,
            ResolveOutcome::Pending { .. } => {
                return Err(CoreError::unavailable(
                    "Resolver is still preparing this source; try again shortly.",
                ));
            }
        };
        let first = links
            .into_iter()
            .next()
            .ok_or_else(|| CoreError::unavailable("Resolver returned no direct playback links."))?;

        let format = detect_stream_format(first.url.expose(), Some(first.file_name.as_str()));
        let is_hls = format == StreamFormat::Hls;
        let is_dash = format == StreamFormat::Dash;
        let expires_at_unix = first.expires_at.map(|ts| ts.0.max(0) as u64);
        let required_headers: Vec<StreamHeader> = Vec::new();
        let ip_bound = entry.ip_bound || entry.tier == SourceTier::HostedFile;

        Ok(MaterializedSource {
            url: first.url,
            format,
            is_hls,
            is_dash,
            required_headers,
            expires_at_unix,
            ip_bound,
            egress_tag,
            refresh_handle: entry.refresh_handle.clone(),
        })
    }

    async fn lookup_uncached(&self, query: &SourceLookupQuery) -> SourceLookupResponse {
        let mut sources = self.local.find_local(query).await;
        let mut warnings = Vec::new();

        let search_query = build_search_query(query);
        let (raw_items, mut fanout_warnings) = self.fanout_sources(&search_query, query.mode).await;
        warnings.append(&mut fanout_warnings);

        let cached_hashes = self.check_debrid_cache(&raw_items, query.mode).await;
        let mut seen = HashSet::new();

        for (source_label, cand) in raw_items {
            let dedupe = cand.locator.dedupe_key();
            if !seen.insert(dedupe) {
                continue;
            }
            if let Some(desc) = self.build_remote_descriptor(source_label, cand, &cached_hashes) {
                sources.push(desc);
            }
        }

        sources.sort_by(|a, b| a.tier.cmp(&b.tier).then_with(|| b.score.cmp(&a.score)));

        SourceLookupResponse {
            cache_hit: false,
            mode: query.mode,
            sources,
            warnings,
        }
    }

    async fn fanout_sources(
        &self,
        search_query: &SearchQuery,
        mode: SourceLookupMode,
    ) -> (Vec<(String, RawCandidate)>, Vec<String>) {
        let sources: Vec<Arc<dyn SearchSource>> = self.registry.search_sources();
        if sources.is_empty() {
            return (Vec::new(), Vec::new());
        }

        let mut set: JoinSet<(String, Result<Vec<RawCandidate>, CoreError>)> = JoinSet::new();
        for source in sources {
            let label = source.id().as_str().to_owned();
            let q = search_query.clone();
            set.spawn(async move {
                let res = source.search(&q).await;
                (label, res)
            });
        }

        let hard_cap = match mode {
            SourceLookupMode::Fast => FAST_HARD_CAP,
            SourceLookupMode::Full => FULL_HARD_CAP,
        };
        let deadline = tokio::time::sleep(hard_cap);
        tokio::pin!(deadline);
        let mut soft_grace: Option<std::pin::Pin<Box<tokio::time::Sleep>>> = None;

        let mut collected = Vec::new();
        let mut warnings = Vec::new();

        loop {
            if set.is_empty() {
                break;
            }
            tokio::select! {
                joined = set.join_next() => {
                    let Some(Ok((label, res))) = joined else {
                        continue;
                    };
                    match res {
                        Ok(items) => {
                            let has_instant = items.iter().any(is_fast_hit);
                            for item in items {
                                collected.push((label.clone(), item));
                            }
                            if mode == SourceLookupMode::Fast && has_instant && soft_grace.is_none() {
                                soft_grace = Some(Box::pin(tokio::time::sleep(FAST_SOFT_GRACE)));
                            }
                        }
                        Err(err) => {
                            warnings.push(format!("{label}: {}", err.message()));
                        }
                    }
                }
                () = async {
                    if let Some(sleep) = soft_grace.as_mut() {
                        sleep.as_mut().await;
                    } else {
                        std::future::pending::<()>().await;
                    }
                } => {
                    set.abort_all();
                    break;
                }
                () = &mut deadline => {
                    warnings.push("source lookup timed out before all sources finished".to_owned());
                    set.abort_all();
                    break;
                }
            }
        }

        (collected, warnings)
    }

    async fn check_debrid_cache(
        &self,
        items: &[(String, RawCandidate)],
        mode: SourceLookupMode,
    ) -> HashSet<String> {
        let mut cached = HashSet::new();
        let checkers: Vec<Arc<dyn CacheChecker>> = self.registry.cache_checkers();
        if checkers.is_empty() {
            return cached;
        }
        let hashes: Vec<_> = items
            .iter()
            .filter_map(|(_, c)| c.info_hash.clone())
            .collect();
        if hashes.is_empty() {
            return cached;
        }
        let budget = match mode {
            SourceLookupMode::Fast => Duration::from_secs(2),
            SourceLookupMode::Full => Duration::from_secs(8),
        };
        for checker in checkers {
            if let Ok(Ok(statuses)) = tokio::time::timeout(budget, checker.check(&hashes)).await {
                for status in statuses {
                    if status.cached {
                        cached.insert(status.hash.to_string());
                    }
                }
            }
        }
        cached
    }

    fn build_remote_descriptor(
        &self,
        source_label: String,
        cand: RawCandidate,
        cached_hashes: &HashSet<String>,
    ) -> Option<SourceDescriptor> {
        let (tier, ip_affinity, ip_bound, is_hls, is_dash) = match &cand.locator {
            Locator::Stream {
                is_hls,
                is_dash,
                ip_bound,
                ..
            } => {
                let affinity = if *ip_bound {
                    IpAffinity::SameEgress
                } else {
                    IpAffinity::CallerPreferred
                };
                (
                    SourceTier::HttpStream,
                    affinity,
                    *ip_bound,
                    *is_hls,
                    *is_dash,
                )
            }
            Locator::HostedFile { .. } => {
                let is_cached = matches!(cand.cache_hint, Some(CacheState::Cached { .. }));
                let tier = if is_cached {
                    SourceTier::DebridCached
                } else {
                    SourceTier::HostedFile
                };
                (tier, IpAffinity::SameEgress, true, false, false)
            }
            Locator::Torrent {
                info_hash: Some(hash),
                ..
            } => {
                let is_cached = matches!(cand.cache_hint, Some(CacheState::Cached { .. }))
                    || cached_hashes.contains(&hash.to_string());
                if !is_cached {
                    return None;
                }
                (
                    SourceTier::DebridCached,
                    IpAffinity::SameEgress,
                    false,
                    false,
                    false,
                )
            }
            _ => return None,
        };

        let parsed = smart_parse(&cand.name);
        let resolution = parsed.resolution.clone();
        let score = score_descriptor(
            tier,
            &cand.name,
            resolution.as_deref(),
            parsed.hdr || parsed.dolby_vision,
        );
        let handle = self.ids.new_id();
        let entry = MaterializeEntry {
            locator: cand.locator,
            tier,
            provider: cand.origin_label.clone().unwrap_or(source_label.clone()),
            ip_bound,
            expires_at: Instant::now() + MATERIALIZE_TTL,
            refresh_handle: handle.clone(),
        };
        self.store_entry(handle.clone(), entry);

        Some(SourceDescriptor {
            id: handle.clone(),
            tier,
            provider: cand.origin_label.unwrap_or(source_label),
            title: cand.name,
            file_name: cand.file_name,
            size_bytes: cand.size_bytes,
            resolution,
            codec: parsed.video_codec,
            hdr: if parsed.dolby_vision {
                Some("DolbyVision".to_owned())
            } else if parsed.hdr {
                Some("HDR".to_owned())
            } else {
                None
            },
            audio_languages: Vec::new(),
            is_hls,
            is_dash,
            ip_affinity,
            ip_bound,
            local_path: None,
            media_probe: None,
            subtitles: Vec::new(),
            materialize_id: Some(handle),
            score,
        })
    }

    fn get_cached(&self, key: &str) -> Option<SourceLookupResponse> {
        let mut guard = self.cache.lock().unwrap_or_else(PoisonError::into_inner);
        let entry = guard.get(key)?;
        if entry.stored_at.elapsed() <= LOOKUP_CACHE_TTL {
            let mut hit = entry.response.clone();
            hit.cache_hit = true;
            return Some(hit);
        }
        guard.remove(key);
        None
    }

    fn put_cached(&self, key: String, response: SourceLookupResponse) {
        let mut guard = self.cache.lock().unwrap_or_else(PoisonError::into_inner);
        if guard.len() >= MAX_CACHE_ENTRIES {
            guard.retain(|_, v| v.stored_at.elapsed() <= LOOKUP_CACHE_TTL);
            if guard.len() >= MAX_CACHE_ENTRIES {
                if let Some(oldest_key) = guard
                    .iter()
                    .min_by_key(|(_, v)| v.stored_at)
                    .map(|(k, _)| k.clone())
                {
                    guard.remove(&oldest_key);
                }
            }
        }
        guard.insert(
            key,
            CachedLookup {
                response,
                stored_at: Instant::now(),
            },
        );
    }

    fn coalesce_lock(&self, key: &str) -> Arc<AsyncMutex<()>> {
        let mut guard = self.inflight.lock().unwrap_or_else(PoisonError::into_inner);
        Arc::clone(
            guard
                .entry(key.to_owned())
                .or_insert_with(|| Arc::new(AsyncMutex::new(()))),
        )
    }

    fn release_coalesce_lock(&self, key: &str) {
        let mut guard = self.inflight.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(lock) = guard.get(key) {
            if Arc::strong_count(lock) <= 1 {
                guard.remove(key);
            }
        }
    }

    fn store_entry(&self, id: String, entry: MaterializeEntry) {
        let mut guard = self.handles.lock().unwrap_or_else(PoisonError::into_inner);
        let now = Instant::now();
        if guard.len() >= MAX_MATERIALIZE_ENTRIES {
            guard.retain(|_, v| v.expires_at > now);
            if guard.len() >= MAX_MATERIALIZE_ENTRIES {
                if let Some(oldest_key) = guard
                    .iter()
                    .min_by_key(|(_, v)| v.expires_at)
                    .map(|(k, _)| k.clone())
                {
                    guard.remove(&oldest_key);
                }
            }
        }
        guard.insert(id, entry);
    }

    fn take_valid_entry(&self, id: &str) -> Option<MaterializeEntry> {
        let mut guard = self.handles.lock().unwrap_or_else(PoisonError::into_inner);
        let now = Instant::now();
        if let Some(entry) = guard.get(id) {
            if entry.expires_at > now {
                return Some(entry.clone());
            }
        }
        guard.remove(id);
        None
    }
}

fn build_search_query(query: &SourceLookupQuery) -> SearchQuery {
    let target = match (query.kind, query.season, query.episode) {
        (crate::domain::media::MediaKind::Series, Some(s), Some(e)) => Target::Episode {
            season: s,
            episode: e,
        },
        (crate::domain::media::MediaKind::Series, Some(s), None) => Target::Season { season: s },
        _ => Target::Movie,
    };
    SearchQuery {
        media: MediaRef {
            kind: query.kind,
            ids: ExternalIds {
                tmdb: query.tmdb_id,
                tvdb: query.tvdb_id,
                imdb: query.imdb_id.clone(),
            },
            title: query.title.clone().unwrap_or_default(),
            year: query.year,
        },
        target,
        aliases: Vec::new(),
    }
}

fn is_fast_hit(cand: &RawCandidate) -> bool {
    matches!(cand.locator, Locator::Stream { .. })
        || matches!(cand.cache_hint, Some(CacheState::Cached { .. }))
}

fn score_descriptor(tier: SourceTier, title: &str, resolution: Option<&str>, has_hdr: bool) -> i32 {
    let base = match tier {
        SourceTier::Local => 10_000,
        SourceTier::DebridCached => 5_000,
        SourceTier::HttpStream => 3_000,
        SourceTier::HostedFile => 1_000,
    };
    let res_bonus = match resolution.unwrap_or("") {
        r if r.contains("2160") || r.eq_ignore_ascii_case("4k") => 400,
        r if r.contains("1440") => 300,
        r if r.contains("1080") => 200,
        r if r.contains("720") => 100,
        _ => 0,
    };
    let hdr_bonus = if has_hdr { 50 } else { 0 };
    let low = title.to_ascii_lowercase();
    let vi_bonus =
        if low.contains("vietdub") || low.contains("vietsub") || low.contains(" thuyết minh") {
            120
        } else {
            0
        };
    base + res_bonus + hdr_bonus + vi_bonus
}

fn detect_stream_format(url: &str, file_name: Option<&str>) -> StreamFormat {
    let low = format!("{} {}", url, file_name.unwrap_or("")).to_ascii_lowercase();
    if low.contains(".m3u8") {
        StreamFormat::Hls
    } else if low.contains(".mpd") {
        StreamFormat::Dash
    } else if low.contains(".mkv") {
        StreamFormat::Mkv
    } else if low.contains(".mp4") || low.contains(".m4v") {
        StreamFormat::Mp4
    } else {
        StreamFormat::Unknown
    }
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[allow(dead_code)]
fn _unused_provider_id_check(_p: ProviderId) {}
