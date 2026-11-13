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
        release::ReleaseCandidate,
        CoreError,
    },
    ports::{CacheChecker, IdGenerator, SearchSource},
};

use super::{
    fanout::{run_fanout, FanoutConfig},
    intent::SearchIntent,
    session::SearchSession,
};

/// Creates search sessions and owns them for their retention.
pub struct SearchService {
    sources: Vec<Arc<dyn SearchSource>>,
    cache_checkers: Vec<Arc<dyn CacheChecker>>,
    bus: Arc<EventBus>,
    ids: Arc<dyn IdGenerator>,
    fanout: FanoutConfig,
    /// How long a finished session stays resolvable.
    retention: Duration,
    sessions: Arc<Mutex<HashMap<SearchId, Arc<SearchSession>>>>,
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
            bus,
            ids,
            fanout: FanoutConfig::default(),
            retention: super::session::DEFAULT_RETENTION,
            sessions: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    /// Sets how long a finished session stays resolvable (a grab may still
    /// refer to it for that long).
    pub fn with_retention(mut self, retention: Duration) -> Self {
        self.retention = retention;
        self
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
        let id = SearchId::new(self.ids.new_id())?;
        let session = Arc::new(SearchSession::new(id.clone(), intent, self.retention));
        self.lock_sessions().insert(id, Arc::clone(&session));
        let future = FanoutFuture {
            session: Arc::clone(&session),
            sources: self.sources.clone(),
            cache_checkers: self.cache_checkers.clone(),
            bus: Arc::clone(&self.bus),
            ids: Arc::clone(&self.ids),
            config: self.fanout,
        };
        Ok((session, future))
    }

    /// The session with the given id, when it exists and is still alive.
    pub fn session(&self, id: &SearchId) -> Option<Arc<SearchSession>> {
        let session = self.lock_sessions().get(id).cloned()?;
        session.is_alive().then_some(session)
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
        if let Some(session) = self.lock_sessions().remove(id) {
            session.finish();
        }
    }

    /// Drops the sessions whose retention has passed and returns how many.
    pub fn prune(&self) -> usize {
        let mut sessions = self.lock_sessions();
        let before = sessions.len();
        sessions.retain(|_, session| session.is_alive());
        before - sessions.len()
    }

    fn lock_sessions(&self) -> std::sync::MutexGuard<'_, HashMap<SearchId, Arc<SearchSession>>> {
        self.sessions.lock().unwrap_or_else(PoisonError::into_inner)
    }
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

#[cfg(test)]
#[path = "service_tests.rs"]
mod tests;
