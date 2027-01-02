//! Running every enabled source: the fan-out of ARCHITECTURE section 6.
//!
//! Every source is asked in parallel, bounded by a per-source timeout, an
//! overall deadline and a concurrency cap (`specs/search.md` rules 22-27).
//! Results are grouped, ranked and inserted into the session as they arrive,
//! and each source's state is published the moment it is known, so the first
//! results show as soon as the fastest source answers (A-M3-1, B-SRCH-02).
//! A failing source is one failed source: the others keep running (rule 26).
//!
//! After the sources, every debrid cache checker is asked once, in batches,
//! and the answers are published as `cache_updated` — the check never delays
//! the results (A-M4-1) and never fails the search.

use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
    time::Duration,
};

use tokio::{
    sync::{mpsc, OwnedSemaphorePermit, Semaphore},
    task::JoinSet,
    time::timeout,
};

use crate::{
    app::events::EventBus,
    domain::{
        event::{DomainEvent, Topic},
        ids::{CandidateId, SourceId},
        info_hash::InfoHash,
        media::Target,
        search::SearchRow,
        CoreError,
    },
    ports::{CacheChecker, IdGenerator, RawCandidate, SearchQuery, SearchSource},
};

use super::{
    group::candidate_from_raw_for_source,
    session::{Batch, SearchSession, SourceState},
};

/// Fan-out limits.
///
/// These are runaway backstops, not work limits. The real bound against a
/// dead connection is the per-request timeout inside each provider (15 s in
/// net_guard, 15 s in the Prowlarr client). A search is allowed to take as
/// long as the indexers and add-ons take: truncating a source's results to
/// hit a deadline loses quality, which is the wrong trade.
#[derive(Debug, Clone, Copy)]
pub struct FanoutConfig {
    /// Wall-clock backstop for the whole search. Set far above any real run
    /// so it never truncates results; a genuinely stuck source is stopped by
    /// its own per-request timeouts instead.
    pub deadline: Duration,
    /// Per-source backstop, same rationale as `deadline`.
    pub source_timeout: Duration,
    /// How many sources run at once.
    pub concurrency: usize,
    /// The cache check after the sources. Bounded per batch by the caller's
    /// own timeout; this is the backstop for the whole check.
    pub cache_timeout: Duration,
}

impl Default for FanoutConfig {
    fn default() -> Self {
        Self {
            deadline: Duration::from_secs(3600),
            source_timeout: Duration::from_secs(1800),
            concurrency: 10,
            cache_timeout: Duration::from_secs(120),
        }
    }
}

/// Streaming messages emitted by one source task as each query completes.
enum SourceMessage {
    Partial {
        source: SourceId,
        target: Target,
        raw: Vec<RawCandidate>,
        id_matched: bool,
    },
    Finished {
        source: SourceId,
        failure: Option<CoreError>,
        unfinished: usize,
        asked: usize,
    },
}

/// Runs the fan-out for a session to completion.
///
/// Returns the sources that never answered within the deadline; each was
/// published as timed out before this returns.
///
/// Dropping the returned future cancels the outstanding source calls: they
/// are aborted when the fan-out is dropped, so no work outlives the future
/// (the ports' contract).
pub async fn run_fanout(
    session: Arc<SearchSession>,
    sources: Vec<Arc<dyn SearchSource>>,
    cache_checkers: Vec<Arc<dyn CacheChecker>>,
    bus: Arc<EventBus>,
    ids: Arc<dyn IdGenerator>,
    config: FanoutConfig,
) -> Vec<SourceId> {
    let permits = Arc::new(Semaphore::new(config.concurrency.max(1)));
    let (tx, mut rx) = mpsc::channel::<SourceMessage>((sources.len() * 4).max(16));
    let mut tasks = JoinSet::new();
    let mut running: Vec<SourceId> = Vec::new();

    for source in sources {
        let queries =
            super::intent::SearchIntent::queries_for(&session.intent, &source.capabilities());
        if queries.is_empty() {
            // The source cannot answer this intent, so it is never called
            // (B-SRCH-05). It is not an error and not a row.
            continue;
        }
        let source_id = source.id();
        let source_label = source.label();
        session.set_source_state(source_id.clone(), SourceState::Searching);
        publish(
            &bus,
            &session,
            DomainEvent::SearchSourceStarted {
                search: session.id.clone(),
                source: source_id.clone(),
                label: source_label,
            },
        );
        running.push(source_id.clone());
        tasks.spawn(run_source(
            source,
            queries,
            Arc::clone(&permits),
            config.source_timeout,
            config.deadline,
            tx.clone(),
        ));
    }
    drop(tx);

    let mut answered: HashSet<SourceId> = HashSet::new();
    let mut accepted_counts: HashMap<SourceId, usize> = HashMap::new();
    let mut timed_out: Vec<SourceId> = Vec::new();
    let mut published_timeout: HashSet<SourceId> = HashSet::new();
    let mut checked_hashes: HashSet<InfoHash> = HashSet::new();
    let mut cache_tasks = JoinSet::new();
    let started = std::time::Instant::now();
    while let Some(message) =
        next_message(&mut rx, config.deadline.saturating_sub(started.elapsed())).await
    {
        match message {
            SourceMessage::Partial {
                source,
                target,
                raw,
                id_matched,
            } => {
                let added = apply_partial(&session, &bus, &ids, &source, target, &raw, id_matched);
                *accepted_counts.entry(source).or_default() += added;
                spawn_streaming_cache_checks(
                    &session,
                    &cache_checkers,
                    &bus,
                    config.cache_timeout,
                    &mut checked_hashes,
                    &mut cache_tasks,
                );
            }
            SourceMessage::Finished {
                source,
                failure,
                unfinished,
                asked,
            } => {
                answered.insert(source.clone());
                if unfinished > 0 {
                    timed_out.push(source.clone());
                    published_timeout.insert(source.clone());
                }
                let count = accepted_counts.get(&source).copied().unwrap_or(0);
                apply_finished(&session, &bus, source, failure, unfinished, asked, count);
            }
        }
    }
    for source in unanswered(&running, &answered) {
        if !timed_out.contains(&source) {
            timed_out.push(source);
        }
    }
    abort_outstanding(&mut tasks).await;
    publish_timeouts(&session, &bus, &timed_out, &published_timeout);
    spawn_streaming_cache_checks(
        &session,
        &cache_checkers,
        &bus,
        config.cache_timeout,
        &mut checked_hashes,
        &mut cache_tasks,
    );
    finish_cache_tasks(&mut cache_tasks, config.cache_timeout).await;
    session.finish();
    publish(
        &bus,
        &session,
        DomainEvent::SearchDone {
            search: session.id.clone(),
            total: session.group_count(),
        },
    );
    timed_out
}

/// One source's calls, each bounded by its own timeout; the queries of one
/// source run one after another under the shared concurrency.
///
/// A query that hits its own bound is reported as unfinished, not as an
/// error: a 24-episode season whose add-on answers 9 s per episode ends with
/// the unfinished part as a timeout, never as "source unavailable"
/// (B-SRCH-15). Waiting for a slot does not count against a query's own
/// bound (B-SRCH-16): the permit is taken before the clock starts.
///
/// The overall deadline bounds the whole batch, so a source that is part way
/// through a season when the deadline passes stops there: the rest of its
/// queries count as unfinished.
async fn run_source(
    source: Arc<dyn SearchSource>,
    queries: Vec<SearchQuery>,
    permits: Arc<Semaphore>,
    bound: Duration,
    deadline: Duration,
    tx: mpsc::Sender<SourceMessage>,
) {
    let source_id = source.id();
    let id_matched = source.capabilities().needs_external_ids;
    let asked = queries.len();
    let mut received_any_raw = false;
    let mut unfinished = 0;
    let mut failure: Option<CoreError> = None;
    let started = std::time::Instant::now();
    for query in queries {
        // The query is bounded by its own limit and by what is left of the
        // search, so it never runs past the deadline.
        let left = deadline.saturating_sub(started.elapsed());
        if left.is_zero() {
            unfinished += 1;
            continue;
        }
        let permit = acquire_slot(&permits).await;
        let outcome = timeout(bound.min(left), source.search(&query)).await;
        drop(permit);
        match outcome {
            Ok(Ok(found)) => {
                if !found.is_empty() {
                    received_any_raw = true;
                    let _ = tx
                        .send(SourceMessage::Partial {
                            source: source_id.clone(),
                            target: query.target,
                            raw: found,
                            id_matched,
                        })
                        .await;
                }
            }
            Ok(Err(error)) => failure = Some(error),
            Err(_) => unfinished += 1,
        }
    }
    let failure = if received_any_raw || unfinished > 0 {
        None
    } else {
        failure
    };
    let _ = tx
        .send(SourceMessage::Finished {
            source: source_id,
            failure,
            unfinished,
            asked,
        })
        .await;
}

/// Waits for one of the shared slots.
///
/// The semaphore is never closed, so this cannot fail; if it somehow did, the
/// future stays pending and the overall deadline ends the search, rather than
/// the search panicking or spinning.
async fn acquire_slot(permits: &Arc<Semaphore>) -> OwnedSemaphorePermit {
    match Arc::clone(permits).acquire_owned().await {
        Ok(permit) => permit,
        Err(_) => futures_util::future::pending::<OwnedSemaphorePermit>().await,
    }
}

/// Waits for the next source message, or `None` at the deadline.
async fn next_message(
    rx: &mut mpsc::Receiver<SourceMessage>,
    remaining: Duration,
) -> Option<SourceMessage> {
    if remaining.is_zero() {
        return None;
    }
    timeout(remaining, rx.recv()).await.ok().flatten()
}

/// The sources that never answered.
fn unanswered(running: &[SourceId], answered: &HashSet<SourceId>) -> Vec<SourceId> {
    running
        .iter()
        .filter(|source| !answered.contains(*source))
        .cloned()
        .collect()
}

/// Aborts the calls that are still running, cancelling their futures.
async fn abort_outstanding(tasks: &mut JoinSet<()>) {
    tasks.abort_all();
    while tasks.join_next().await.is_some() {}
}

/// What the browser is told when a source did not answer in time.
const TIMED_OUT_REASON: &str = "timed out";

/// Applies one partial batch from a source and publishes what changed.
fn apply_partial(
    session: &Arc<SearchSession>,
    bus: &Arc<EventBus>,
    ids: &Arc<dyn IdGenerator>,
    source: &SourceId,
    target: Target,
    raw: &[RawCandidate],
    id_matched: bool,
) -> usize {
    let candidates: Vec<_> = raw
        .iter()
        .filter_map(|item| {
            let id = CandidateId::new(ids.new_id()).ok()?;
            candidate_from_raw_for_source(item, source, id, &session.intent, Some(target), id_matched)
        })
        .collect();
    let count = candidates.len();
    let batch: Batch = session.add_candidates(candidates);
    publish_candidates(bus, session, source, &batch);
    count
}

/// Records the terminal state of a source and publishes its completion event.
fn apply_finished(
    session: &Arc<SearchSession>,
    bus: &Arc<EventBus>,
    source: SourceId,
    failure: Option<CoreError>,
    unfinished: usize,
    asked: usize,
    count: usize,
) {
    if let Some(error) = failure {
        let state = SourceState::Failed {
            message: error.to_string(),
        };
        session.set_source_state(source.clone(), state);
        publish(
            bus,
            session,
            DomainEvent::SearchSourceFailed {
                search: session.id.clone(),
                source,
                message: error.to_string(),
            },
        );
        return;
    }
    // A source that answered every query is done; one that left some
    // unanswered has timed out, and says so (B-SRCH-15).
    let state = if unfinished > 0 {
        SourceState::TimedOut
    } else {
        SourceState::Done { count }
    };
    session.set_source_state(source.clone(), state);
    if unfinished > 0 {
        publish(
            bus,
            session,
            DomainEvent::SearchSourceFailed {
                search: session.id.clone(),
                source,
                message: format!("{unfinished} of {asked} searches did not answer in time"),
            },
        );
    } else {
        publish(
            bus,
            session,
            DomainEvent::SearchSourceFinished {
                search: session.id.clone(),
                source,
                count,
            },
        );
    }
}

/// Marks timed-out sources that have not already published a partial-timeout state.
fn publish_timeouts(
    session: &Arc<SearchSession>,
    bus: &Arc<EventBus>,
    timed_out: &[SourceId],
    published_timeout: &HashSet<SourceId>,
) {
    for source in timed_out {
        if published_timeout.contains(source) {
            continue;
        }
        session.set_source_state(source.clone(), SourceState::TimedOut);
        publish(
            bus,
            session,
            DomainEvent::SearchSourceFailed {
                search: session.id.clone(),
                source: source.clone(),
                message: TIMED_OUT_REASON.to_owned(),
            },
        );
    }
}

/// Immediately dispatches a background Debrid cache check for any newly discovered
/// unchecked torrent hashes without waiting for slower sources to finish.
fn spawn_streaming_cache_checks(
    session: &Arc<SearchSession>,
    checkers: &[Arc<dyn CacheChecker>],
    bus: &Arc<EventBus>,
    bound: Duration,
    checked_hashes: &mut HashSet<InfoHash>,
    cache_tasks: &mut JoinSet<()>,
) {
    if checkers.is_empty() {
        return;
    }
    let new_hashes: Vec<InfoHash> = session
        .unchecked_torrent_hashes()
        .into_iter()
        .filter(|hash| checked_hashes.insert(hash.clone()))
        .collect();
    if new_hashes.is_empty() {
        return;
    }
    let session = Arc::clone(session);
    let checkers = checkers.to_vec();
    let bus = Arc::clone(bus);
    cache_tasks.spawn(async move {
        run_cache_checks_for_hashes(&session, &checkers, &bus, &new_hashes, bound).await;
    });
}

/// Waits for all in-flight streaming cache checks up to `bound`, then aborts stragglers.
async fn finish_cache_tasks(cache_tasks: &mut JoinSet<()>, bound: Duration) {
    let _ = timeout(bound, async {
        while cache_tasks.join_next().await.is_some() {}
    })
    .await;
    abort_outstanding(cache_tasks).await;
}

/// Queries each cache checker for `hashes` and immediately publishes `SearchCacheUpdated`.
///
/// A failing or timed-out check is logged and skipped, never failing the search.
async fn run_cache_checks_for_hashes(
    session: &Arc<SearchSession>,
    checkers: &[Arc<dyn CacheChecker>],
    bus: &Arc<EventBus>,
    hashes: &[InfoHash],
    bound: Duration,
) {
    if hashes.is_empty() {
        return;
    }
    let mut updates = Vec::new();
    let mut first_source: Option<SourceId> = None;
    for checker in checkers {
        for batch in hashes.chunks(checker.max_batch().max(1)) {
            match timeout(bound, checker.check(batch)).await {
                Ok(Ok(statuses)) => {
                    if first_source.is_none() {
                        first_source = SourceId::new(checker.id().to_string()).ok();
                    }
                    for status in statuses {
                        updates.push((
                            status.hash,
                            status.cached,
                            checker.id().clone(),
                            status.files,
                        ));
                    }
                }
                Ok(Err(error)) => {
                    tracing::warn!(
                        checker = %checker.id(),
                        hashes = batch.len(),
                        %error,
                        "debrid cache check failed"
                    );
                }
                Err(_) => {
                    tracing::warn!(
                        checker = %checker.id(),
                        hashes = batch.len(),
                        "debrid cache check timed out"
                    );
                }
            }
        }
    }
    if updates.is_empty() {
        return;
    }
    let (changed, updated_rows) = session.apply_cache_results(&updates);
    if !changed.is_empty() {
        publish(
            bus,
            session,
            DomainEvent::SearchCacheUpdated {
                search: session.id.clone(),
                updates: changed,
            },
        );
    }
    if !updated_rows.is_empty() {
        if let Some(source) = first_source.or_else(|| SourceId::new("debrid").ok()) {
            publish(
                bus,
                session,
                DomainEvent::SearchCandidates {
                    search: session.id.clone(),
                    source,
                    rows: updated_rows,
                    placements: Vec::new(),
                },
            );
        }
    }
}

/// Publishes one event on the search topic.
fn publish(bus: &Arc<EventBus>, session: &Arc<SearchSession>, event: DomainEvent) {
    bus.publish(
        Topic::Search {
            search: session.id.clone(),
        },
        event,
    );
}

/// Publishes one batch's rows and placements.
///
/// The rows carry no locator: the browser holds a candidate id and never a
/// download URL (A-M3-5, spec rule 4.6).
fn publish_candidates(
    bus: &Arc<EventBus>,
    session: &Arc<SearchSession>,
    source: &SourceId,
    batch: &Batch,
) {
    if batch.rows.is_empty() {
        return;
    }
    let rows: Vec<SearchRow> = batch
        .rows
        .iter()
        .filter_map(|(_, group)| group.to_row())
        .collect();
    publish(
        bus,
        session,
        DomainEvent::SearchCandidates {
            search: session.id.clone(),
            source: source.clone(),
            rows,
            placements: batch.placements.clone(),
        },
    );
}

#[cfg(test)]
#[path = "fanout_tests.rs"]
mod tests;
