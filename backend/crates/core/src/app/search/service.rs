//! The search service: what the rest of the application calls.
//!
//! One search is one session. [`SearchService::start`] builds the session,
//! hands the fan-out to the task caller, and keeps the session for its
//! retention so a grab can resolve a candidate id and the Newznab emulation
//! can reuse the same search. Cancelling drops the fan-out, which aborts the
//! outstanding source calls (A-M3-6).

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use crate::{
    app::events::EventBus,
    domain::{
        ids::{CandidateId, SearchId},
        media::{MediaKind, MediaRef, Target},
        release::ReleaseCandidate,
        CoreError,
    },
    ports::{CacheChecker, IdGenerator, MetadataProvider, SearchSource},
};

use super::{
    fanout::{run_fanout, FanoutConfig},
    intent::{SearchIntent, SearchRequest},
    session::SearchSession,
};

/// Canonical identity of a media item used to match warm-cache entries.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum MediaCacheIdentity {
    Tmdb(u32),
    Tvdb(u32),
    Imdb(String),
    Title { title: String, year: Option<u16> },
}

/// Canonical cache key for warm-cache reuse and in-flight deduplication.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SearchCacheKey {
    pub kind: MediaKind,
    pub identity: MediaCacheIdentity,
    pub target: Target,
}

impl SearchCacheKey {
    /// Builds a canonical key from a [`SearchRequest`].
    pub fn from_request(request: &SearchRequest) -> Self {
        Self::from_media_target(&request.media, request.target)
    }

    /// Builds a canonical key from a [`SearchIntent`].
    pub fn from_intent(intent: &SearchIntent) -> Self {
        Self::from_media_target(&intent.media, intent.target)
    }

    fn from_media_target(media: &MediaRef, target: Target) -> Self {
        let identity = if let Some(tmdb) = media.ids.tmdb.filter(|id| *id > 0) {
            MediaCacheIdentity::Tmdb(tmdb)
        } else if let Some(tvdb) = media.ids.tvdb.filter(|id| *id > 0) {
            MediaCacheIdentity::Tvdb(tvdb)
        } else if let Some(imdb) = media
            .ids
            .imdb
            .as_deref()
            .map(|value| value.trim().to_ascii_lowercase())
            .filter(|value| !value.is_empty())
        {
            MediaCacheIdentity::Imdb(imdb)
        } else {
            let title = media
                .title
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .to_lowercase();
            MediaCacheIdentity::Title {
                title,
                year: media.year,
            }
        };
        Self {
            kind: media.kind,
            identity,
            target,
        }
    }
}

/// Result of [`SearchService::start_or_resume`].
pub enum StartOutcome {
    /// A brand-new session was started (and any `evicted` sessions were stopped).
    Started {
        session: Arc<SearchSession>,
        fanout: FanoutFuture,
        evicted: Vec<SearchId>,
    },
    /// An already-running session for the same target was reused.
    Resumed(Arc<SearchSession>),
    /// A finished session still inside its warm-cache TTL was reused.
    Cached(Arc<SearchSession>),
}

struct StoredSearch {
    // Enrichment can add a higher-priority ID or fill in a missing year.
    requested: SearchCacheKey,
    session: Arc<SearchSession>,
}

impl StoredSearch {
    fn matches(&self, key: &SearchCacheKey) -> bool {
        if self.requested.kind != key.kind || self.requested.target != key.target {
            return false;
        }
        // A reloaded page may know only one of the title's resolved IDs.
        let media = &self.session.intent.media;
        match &key.identity {
            MediaCacheIdentity::Tmdb(id) => media.ids.tmdb == Some(*id),
            MediaCacheIdentity::Tvdb(id) => media.ids.tvdb == Some(*id),
            MediaCacheIdentity::Imdb(id) => media
                .ids
                .imdb
                .as_deref()
                .is_some_and(|value| value.trim().eq_ignore_ascii_case(id)),
            MediaCacheIdentity::Title { .. } => {
                self.requested == *key || SearchCacheKey::from_intent(&self.session.intent) == *key
            }
        }
    }
}

/// Creates search sessions and owns them for their retention.
pub struct SearchService {
    sources: Vec<Arc<dyn SearchSource>>,
    cache_checkers: Vec<Arc<dyn CacheChecker>>,
    metadata: Vec<Arc<dyn MetadataProvider>>,
    registry: Option<Arc<crate::app::registry::Registry>>,
    bus: Arc<EventBus>,
    ids: Arc<dyn IdGenerator>,
    fanout: FanoutConfig,
    /// How long a finished session stays resolvable.
    retention: Duration,
    /// How long the metadata step may take before the sources are asked
    /// without its answers (B-SRCH-05).
    enrich_bound: Duration,
    sessions: Mutex<HashMap<SearchId, StoredSearch>>,
    starts: Mutex<HashMap<SearchCacheKey, Arc<tokio::sync::Mutex<()>>>>,
}

impl SearchService {
    /// A service over the given sources, checkers, bus and id generator.
    pub fn new(
        sources: Vec<Arc<dyn SearchSource>>,
        cache_checkers: Vec<Arc<dyn CacheChecker>>,
        bus: Arc<EventBus>,
        ids: Arc<dyn IdGenerator>,
    ) -> Self {
        Self {
            sources,
            cache_checkers,
            metadata: Vec::new(),
            registry: None,
            bus,
            ids,
            fanout: FanoutConfig::default(),
            retention: super::session::DEFAULT_RETENTION,
            enrich_bound: DEFAULT_ENRICH_BOUND,
            sessions: Mutex::default(),
            starts: Mutex::default(),
        }
    }

    /// Reads enabled plugin ports for each search; running searches keep their adapters.
    pub fn with_registry(mut self, registry: Arc<crate::app::registry::Registry>) -> Self {
        self.registry = Some(registry);
        self
    }

    /// The metadata providers that resolve a request's alternative titles.
    ///
    /// Without any, a request is searched as it was given; with one, the
    /// aliases (and a season's episode count) are resolved under a short
    /// bound so they never delay the first source request (B-SRCH-05).
    pub fn with_metadata(mut self, metadata: Vec<Arc<dyn MetadataProvider>>) -> Self {
        self.metadata = metadata;
        self
    }

    /// Sets how long a finished session stays resolvable (a grab may still
    /// refer to it for that long).
    pub fn with_retention(mut self, retention: Duration) -> Self {
        self.retention = retention;
        self
    }

    /// Sets how long the metadata step may take. The sources are asked with
    /// whatever the step resolved, so a slow or failing provider costs at most
    /// this long (B-SRCH-05, B-SRCH-06).
    pub fn with_enrich_bound(mut self, bound: Duration) -> Self {
        self.enrich_bound = bound;
        self
    }

    /// Resolves a request's alternative titles, external IDs, and season
    /// episode counts by merging answers from all configured metadata providers
    /// within `enrich_bound`.
    ///
    /// A provider that fails or does not answer leaves the intent with whatever
    /// the others contributed; nothing is cached here, so the next search asks
    /// again and picks the titles up once the provider recovers (B-SRCH-06).
    /// The episode index is resolved the same way, once per search (B-SRCH-07).
    pub async fn resolve(&self, request: &SearchRequest) -> SearchIntent {
        use futures_util::stream::{FuturesUnordered, StreamExt};

        let intent = SearchIntent::from_request(request);
        if self.enrich_bound.is_zero() {
            return intent;
        }
        let mut metadata = self.metadata.clone();
        if let Some(registry) = &self.registry {
            metadata.extend(registry.metadata_providers());
        }
        if metadata.is_empty() {
            return intent;
        }
        let mut pending: FuturesUnordered<_> = metadata
            .into_iter()
            .map(|provider| {
                let media = request.media.clone();
                async move { provider.details(&media).await }
            })
            .collect();
        let mut merged = Some(intent);
        let _ = tokio::time::timeout(self.enrich_bound, async {
            while let Some(outcome) = pending.next().await {
                if let Ok(details) = outcome {
                    if let Some(current) = merged.take() {
                        merged = Some(current.with_details(&details));
                    }
                }
            }
        })
        .await;
        merged.unwrap_or_else(|| SearchIntent::from_request(request))
    }

    /// Overrides the fan-out limits (the season variant runs a longer deadline,
    /// `specs/search.md` rule 22).
    pub fn with_fanout_config(mut self, fanout: FanoutConfig) -> Self {
        self.fanout = fanout;
        self
    }

    /// Starts one search and returns the session, together with the future
    /// that drives it.
    ///
    /// The caller decides where the fan-out runs (the server hands it to its
    /// task supervisor); when the future is dropped, the search is cancelled.
    /// This keeps the core free of any spawning policy, and lets the tests
    /// drive the fan-out inline.
    pub fn start(
        &self,
        intent: SearchIntent,
    ) -> Result<(Arc<SearchSession>, FanoutFuture), CoreError> {
        self.start_keyed(SearchCacheKey::from_intent(&intent), intent)
    }

    fn start_keyed(
        &self,
        requested: SearchCacheKey,
        intent: SearchIntent,
    ) -> Result<(Arc<SearchSession>, FanoutFuture), CoreError> {
        let id = SearchId::new(self.ids.new_id())?;
        let session = Arc::new(SearchSession::new(id.clone(), intent, self.retention));
        self.lock_sessions().insert(
            id,
            StoredSearch {
                requested,
                session: Arc::clone(&session),
            },
        );
        let mut sources = self.sources.clone();
        let mut cache_checkers = self.cache_checkers.clone();
        if let Some(registry) = &self.registry {
            sources.extend(registry.search_sources());
            cache_checkers.extend(registry.cache_checkers());
        }
        let future = FanoutFuture {
            session: Arc::clone(&session),
            sources,
            cache_checkers,
            bus: Arc::clone(&self.bus),
            ids: Arc::clone(&self.ids),
            config: self.fanout,
        };
        Ok((session, future))
    }

    /// Resolves a request's metadata, then starts the search for it.
    ///
    /// The resolution is bounded by [`SearchService::with_enrich_bound`], so
    /// the first source request is sent within that bound however slow the
    /// metadata providers are (B-SRCH-05).
    pub async fn start_request(
        &self,
        request: SearchRequest,
    ) -> Result<(Arc<SearchSession>, FanoutFuture), CoreError> {
        let intent = self.resolve(&request).await;
        self.start_keyed(SearchCacheKey::from_request(&request), intent)
    }

    /// Reuses an alive running or warm-cached session for the same target when
    /// `!force_refresh`; otherwise evicts matching sessions and starts fresh.
    pub async fn start_or_resume(
        &self,
        request: SearchRequest,
        force_refresh: bool,
    ) -> Result<StartOutcome, CoreError> {
        let key = SearchCacheKey::from_request(&request);
        // Serialize only identical starts, including the metadata await. Retain a
        // gate only while a caller holds it or is waiting (also safe on abort).
        let gate = {
            let mut starts = self.starts.lock().unwrap_or_else(PoisonError::into_inner);
            starts.retain(|_, lock| Arc::strong_count(lock) > 1);
            Arc::clone(starts.entry(key.clone()).or_default())
        };
        let _guard = gate.lock().await;
        self.prune();
        let evicted = match self.find_or_evict_cached(&key, force_refresh) {
            CacheLookup::Resumed(session) => return Ok(StartOutcome::Resumed(session)),
            CacheLookup::Cached(session) => return Ok(StartOutcome::Cached(session)),
            CacheLookup::Miss(evicted) => evicted,
        };
        let intent = self.resolve(&request).await;
        let (session, fanout) = self.start_keyed(key, intent)?;
        Ok(StartOutcome::Started {
            session,
            fanout,
            evicted,
        })
    }

    fn find_or_evict_cached(&self, key: &SearchCacheKey, force_refresh: bool) -> CacheLookup {
        let mut sessions = self.lock_sessions();
        if force_refresh {
            let matching: Vec<SearchId> = sessions
                .iter()
                .filter(|(_, stored)| stored.matches(key))
                .map(|(id, _)| id.clone())
                .collect();
            for id in &matching {
                if let Some(stored) = sessions.remove(id) {
                    stored.session.finish();
                }
            }
            return CacheLookup::Miss(matching);
        }
        let mut best_cached: Option<Arc<SearchSession>> = None;
        for stored in sessions.values().filter(|stored| stored.matches(key)) {
            let session = &stored.session;
            if !session.is_finished() {
                return CacheLookup::Resumed(Arc::clone(session));
            }
            let is_newer = best_cached
                .as_ref()
                .is_none_or(|prev| session.age() < prev.age());
            if is_newer {
                best_cached = Some(Arc::clone(session));
            }
        }
        match best_cached {
            Some(session) => CacheLookup::Cached(session),
            None => CacheLookup::Miss(Vec::new()),
        }
    }

    /// The session with the given id, when it exists and is still alive.
    pub fn session(&self, id: &SearchId) -> Option<Arc<SearchSession>> {
        let sessions = self.lock_sessions();
        let session = &sessions.get(id)?.session;
        session.is_alive().then(|| Arc::clone(session))
    }

    /// The candidate a grab refers to, within one live session.
    pub fn candidate(
        &self,
        session: &SearchId,
        candidate: &CandidateId,
    ) -> Option<ReleaseCandidate> {
        self.session(session)?.candidate(candidate)
    }

    /// Cancels a session: it stops answering and is dropped from the map.
    pub fn cancel(&self, id: &SearchId) {
        if let Some(stored) = self.lock_sessions().remove(id) {
            stored.session.finish();
        }
    }

    /// Drops the sessions whose retention has passed and returns how many.
    pub fn prune(&self) -> usize {
        let mut sessions = self.lock_sessions();
        let before = sessions.len();
        sessions.retain(|_, stored| stored.session.is_alive());
        before - sessions.len()
    }

    fn lock_sessions(&self) -> std::sync::MutexGuard<'_, HashMap<SearchId, StoredSearch>> {
        self.sessions.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

enum CacheLookup {
    Resumed(Arc<SearchSession>),
    Cached(Arc<SearchSession>),
    Miss(Vec<SearchId>),
}

/// The future that drives one search session.
///
/// Dropping it cancels the search: the outstanding source calls are aborted
/// (the ports' contract — no work outlives the future).
pub struct FanoutFuture {
    session: Arc<SearchSession>,
    sources: Vec<Arc<dyn SearchSource>>,
    cache_checkers: Vec<Arc<dyn CacheChecker>>,
    bus: Arc<EventBus>,
    ids: Arc<dyn IdGenerator>,
    config: FanoutConfig,
}

impl FanoutFuture {
    /// Drives the fan-out to completion, publishing the events as they happen.
    pub async fn run(self) -> Vec<crate::domain::ids::SourceId> {
        run_fanout(
            self.session,
            self.sources,
            self.cache_checkers,
            self.bus,
            self.ids,
            self.config,
        )
        .await
    }
}

/// How long a search session stays resolvable after it finishes; exported for
/// the API layer's session lifetime documentation.
pub const SESSION_RETENTION: Duration = super::session::DEFAULT_RETENTION;

/// How long the metadata step may take before the sources are asked without
/// its answers.
///
/// The acceptance scenario asks for the first source request within 500 ms
/// (B-SRCH-05), so the bound is below that: a slow provider costs the search
/// this much, not more.
pub const DEFAULT_ENRICH_BOUND: Duration = Duration::from_millis(400);

#[cfg(test)]
#[path = "service_tests.rs"]
mod tests;
