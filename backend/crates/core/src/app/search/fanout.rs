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

use std::{collections::HashSet, sync::Arc, time::Duration};

use tokio::{
    sync::{mpsc, Semaphore},
    task::JoinSet,
    time::timeout,
};

use crate::{
    app::events::EventBus,
    domain::{
        event::{DomainEvent, Topic},
        ids::{CandidateId, SourceId},
        search::SearchRow,
        CoreError,
    },
    ports::{CacheChecker, IdGenerator, RawCandidate, SearchQuery, SearchSource},
};

use super::{
    group::candidate_from_raw,
    session::{Batch, SearchSession, SourceState},
};

/// Fan-out limits.
///
/// The defaults follow `specs/search.md` rule 22: an overall deadline of 30 s,
/// a per-source bound of 20 s and 4 concurrent source calls.
#[derive(Debug, Clone, Copy)]
pub struct FanoutConfig {
    /// Wall-clock deadline for the whole search.
    pub deadline: Duration,
    /// One source never runs longer than this.
    pub source_timeout: Duration,
    /// How many sources run at once.
    pub concurrency: usize,
    /// The cache check after the sources.
    pub cache_timeout: Duration,
}

impl Default for FanoutConfig {
    fn default() -> Self {
        Self {
            deadline: Duration::from_secs(30),
            source_timeout: Duration::from_secs(20),
            concurrency: 4,
            cache_timeout: Duration::from_secs(10),
        }
    }
}

/// One source's answer.
struct SourceAnswer {
    source: SourceId,
    outcome: Result<Vec<RawCandidate>, CoreError>,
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
    let (tx, mut rx) = mpsc::channel::<SourceAnswer>(sources.len().max(1));
    let mut tasks = JoinSet::new();
    let mut running: Vec<SourceId> = Vec::new();

    for source in sources {
        let Some(query) =
            super::intent::SearchIntent::query_for(&session.intent, &source.capabilities())
        else {
            // The source cannot answer this intent, so it is never called
            // (B-SRCH-05). It is not an error and not a row.
            continue;
        };
        let source_id = source.id();
        publish(
            &bus,
            &session,
            DomainEvent::SearchSourceStarted {
                search: session.id.clone(),
                source: source_id.clone(),
                label: source_id.to_string(),
            },
        );
        running.push(source_id.clone());
        tasks.spawn(run_source(
            source,
            query,
            Arc::clone(&permits),
            config.source_timeout,
            tx.clone(),
        ));
    }
    drop(tx);

    let mut answered: HashSet<SourceId> = HashSet::new();
    let mut timed_out: Vec<SourceId> = Vec::new();
    let mut timed_out_by_bound: HashSet<SourceId> = HashSet::new();
    let started = std::time::Instant::now();
    while let Some(answer) =
        next_answer(&mut rx, config.deadline.saturating_sub(started.elapsed())).await
    {
        answered.insert(answer.source.clone());
        // A source that ran past its own bound is timed out even though it
        // answered (the answer carries the timeout as its error). Its state
        // and event are published by `apply_answer`.
        if let Err(error) = &answer.outcome {
            if error.message() == TIMED_OUT {
                timed_out.push(answer.source.clone());
                timed_out_by_bound.insert(answer.source.clone());
            }
        }
        apply_answer(&session, &bus, &ids, answer);
    }
    // The deadline cut the rest off: they never answered at all.
    for source in unanswered(&running, &answered) {
        if !timed_out.contains(&source) {
            timed_out.push(source);
        }
    }
    abort_outstanding(&mut tasks).await;
    for source in &timed_out {
        if timed_out_by_bound.contains(source) {
            continue;
        }
        session.set_source_state(source.clone(), SourceState::TimedOut);
        publish(
            &bus,
            &session,
            DomainEvent::SearchSourceFailed {
                search: session.id.clone(),
                source: source.clone(),
                message: "timed out".to_owned(),
            },
        );
    }
    run_cache_checks(&session, &cache_checkers, &bus, config.cache_timeout).await;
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

/// One source call, bounded by its own timeout and the shared concurrency.
async fn run_source(
    source: Arc<dyn SearchSource>,
    query: SearchQuery,
    permits: Arc<Semaphore>,
    bound: Duration,
    tx: mpsc::Sender<SourceAnswer>,
) {
    let source_id = source.id();
    // Waiting for a slot does not count against the source's own bound
    // (B-SRCH-16): the permit is taken before the clock starts.
    let outcome = timeout(bound, async {
        let _permit = permits.acquire_owned().await;
        source.search(&query).await
    })
    .await
    .unwrap_or_else(|_| Err(CoreError::unavailable(TIMED_OUT)));
    let _ = tx
        .send(SourceAnswer {
            source: source_id,
            outcome,
        })
        .await;
}

/// Waits for the next source answer, or `None` at the deadline.
async fn next_answer(
    rx: &mut mpsc::Receiver<SourceAnswer>,
    remaining: Duration,
) -> Option<SourceAnswer> {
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

/// The message a timed-out source carries.
const TIMED_OUT: &str = "source timed out";

/// Applies one answer to the session and publishes what changed.
fn apply_answer(
    session: &Arc<SearchSession>,
    bus: &Arc<EventBus>,
    ids: &Arc<dyn IdGenerator>,
    answer: SourceAnswer,
) {
    match answer.outcome {
        Ok(raw) => {
            let candidates: Vec<_> = raw
                .iter()
                .filter_map(|item| {
                    let id = CandidateId::new(ids.new_id()).ok()?;
                    candidate_from_raw(item, &answer.source, id, &session.intent)
                })
                .collect();
            let count = candidates.len();
            let batch: Batch = session.add_candidates(candidates);
            publish_candidates(bus, session, &answer.source, &batch);
            session.set_source_state(answer.source.clone(), SourceState::Done { count });
            publish(
                bus,
                session,
                DomainEvent::SearchSourceFinished {
                    search: session.id.clone(),
                    source: answer.source.clone(),
                    count,
                },
            );
        }
        Err(error) => {
            let timed = error.message() == TIMED_OUT;
            let state = if timed {
                SourceState::TimedOut
            } else {
                SourceState::Failed {
                    message: error.to_string(),
                }
            };
            session.set_source_state(answer.source.clone(), state);
            publish(
                bus,
                session,
                DomainEvent::SearchSourceFailed {
                    search: session.id.clone(),
                    source: answer.source.clone(),
                    message: if timed {
                        "timed out".to_owned()
                    } else {
                        error.to_string()
                    },
                },
            );
        }
    }
}

/// The cache check after every source has answered (spec rule 2.11).
///
/// Every checker is asked once per batch of hashes; a failing check is
/// skipped, never an error. Answers that changed a candidate's state are
/// published as one `cache_updated` event.
async fn run_cache_checks(
    session: &Arc<SearchSession>,
    checkers: &[Arc<dyn CacheChecker>],
    bus: &Arc<EventBus>,
    bound: Duration,
) {
    let hashes = session.torrent_hashes();
    if hashes.is_empty() {
        return;
    }
    let mut updates = Vec::new();
    for checker in checkers {
        for batch in hashes.chunks(checker.max_batch().max(1)) {
            let Ok(statuses) = timeout(bound, checker.check(batch)).await else {
                continue;
            };
            let Ok(statuses) = statuses else {
                continue;
            };
            for status in statuses {
                updates.push((status.hash, status.cached, checker.id().clone()));
            }
        }
    }
    if updates.is_empty() {
        return;
    }
    let changed = session.apply_cache_stats(&updates);
    if changed.is_empty() {
        return;
    }
    publish(
        bus,
        session,
        DomainEvent::SearchCacheUpdated {
            search: session.id.clone(),
            updates: changed,
        },
    );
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
