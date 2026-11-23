//! Runs one job: every file in order, with retries, link refresh and backoff.
//!
//! Retries happen here, inside the engine, with the policy of `retry.rs`. Only
//! when that policy gives up does the job end `Errored`, with an error class the
//! acquisition supervisor uses to wait, try another plan step, or fail.

use std::{sync::atomic::Ordering, sync::Arc, time::Duration};

use flasharr_core::{
    domain::{ids::ProviderId, CoreError},
    ports::{JobPayload, LinkResolver},
};
use tokio_util::sync::CancellationToken;

use crate::{
    job::{FileTarget, Job},
    limits::SpeedLimiter,
    retry::{self, Action, Budget, Failure, Kind},
    transfer::{self, Transfer},
};

/// Finds the resolver of a configured provider instance.
pub type ResolverLookup = Arc<dyn Fn(&ProviderId) -> Option<Arc<dyn LinkResolver>> + Send + Sync>;

/// How a run ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunEnd {
    /// Every file is in place.
    Finished,
    /// Cancelled: paused, removed or pre-empted. The scheduler knows which.
    Stopped,
    /// The retry policy gave up.
    Failed(CoreError),
}

/// What a run needs from the engine.
pub struct RunContext {
    pub http: reqwest::Client,
    pub idle_timeout: Duration,
    /// Replaces every retry delay; tests use a few milliseconds.
    pub delay_override: Option<Duration>,
    pub limiter: Arc<SpeedLimiter>,
    pub resolvers: ResolverLookup,
    /// Connections per segmented file (ADR-0018); set by `apply_settings`.
    pub workers: std::sync::Mutex<crate::segment::workers::Workers>,
    /// The embedded BitTorrent engine, when started (ADR-0018).
    pub bt: std::sync::Mutex<Option<Arc<crate::bt::Bt>>>,
}

impl RunContext {
    /// A snapshot of the BitTorrent engine handle, when one is running.
    pub fn bt(&self) -> Option<Arc<crate::bt::Bt>> {
        self.bt
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }
}

impl RunContext {
    /// A snapshot of the segmented-transfer configuration.
    pub fn workers(&self) -> crate::segment::workers::Workers {
        *self
            .workers
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

/// Runs `job` until it finishes, fails or is cancelled.
pub async fn run_job(ctx: &RunContext, job: &Job, cancel: &CancellationToken) -> RunEnd {
    // Native torrents run through the embedded BitTorrent engine (ADR-0018).
    if matches!(job.payload, JobPayload::Torrent(_)) {
        return run_torrent(ctx, job, cancel).await;
    }
    for file in &job.files {
        if let Err(end) = run_file(ctx, job, file, cancel).await {
            return end;
        }
    }
    RunEnd::Finished
}

/// One torrent job through the embedded engine: metadata, download into the
/// staging folder, then the shared retry policy wraps failures.
async fn run_torrent(ctx: &RunContext, job: &Job, cancel: &CancellationToken) -> RunEnd {
    let bt = match ctx.bt() {
        Some(bt) => bt,
        None => {
            return RunEnd::Failed(CoreError::unavailable(
                "The BitTorrent engine is not running in this build.",
            ))
        }
    };
    // The torrent's progress lives in rqbit's stats; the runner samples it
    // while the download future runs, into the job's atomic counters, so the
    // engine's existing 1 s ticker publishes WS deltas unchanged.
    let sampler = {
        let bt = Arc::clone(&bt);
        let payload = job.payload.clone();
        let folder = job.folder.display().to_string();
        let done = job.bt_done.clone();
        let total = job.bt_total.clone();
        let cancel = cancel.clone();
        tokio::spawn(async move {
            while !cancel.is_cancelled() {
                tokio::time::sleep(std::time::Duration::from_millis(1000)).await;
                if let Ok(Some(handle)) = bt.handle(&payload, &folder).await {
                    let (done_bytes, total_bytes) = bt.progress_of(&handle);
                    done.store(done_bytes, std::sync::atomic::Ordering::Relaxed);
                    total.store(total_bytes, std::sync::atomic::Ordering::Relaxed);
                }
            }
        })
    };
    let mut budget = Budget::default();
    loop {
        let payload = job.payload.clone();
        let folder = job.folder.display().to_string();
        let outcome = tokio::select! {
            () = cancel.cancelled() => return RunEnd::Stopped,
            result = bt.run(&payload, &folder) => result,
        };
        let _ = &sampler;
        match outcome {
            Ok(()) => return RunEnd::Finished,
            Err(Failure::Cancelled) => return RunEnd::Stopped,
            Err(failure) => match retry::action_for(&failure) {
                retry::Action::Fail(error) => return RunEnd::Failed(error),
                retry::Action::Retry { kind, max, delay } => {
                    if !budget.allow(kind, max) {
                        return RunEnd::Failed(retry::exhausted(&failure));
                    }
                    if wait(ctx, delay, cancel).await.is_err() {
                        return RunEnd::Stopped;
                    }
                }
                retry::Action::Refresh { .. } => return RunEnd::Failed(retry::exhausted(&failure)),
            },
        }
    }
}

async fn run_file(
    ctx: &RunContext,
    job: &Job,
    file: &Arc<FileTarget>,
    cancel: &CancellationToken,
) -> Result<(), RunEnd> {
    let transfer = Transfer {
        http: &ctx.http,
        idle_timeout: ctx.idle_timeout,
        limiter: Arc::clone(&ctx.limiter),
        cancel,
        workers: ctx.workers(),
    };
    let mut budget = Budget::default();
    let mut pending: Option<Failure> = None;
    loop {
        let failure = match pending.take() {
            Some(failure) => failure,
            None => {
                let before = file.done.load(Ordering::Relaxed);
                match transfer::attempt(&transfer, file).await {
                    Ok(()) => return Ok(()),
                    Err(failure) => {
                        if file.done.load(Ordering::Relaxed) > before {
                            budget.reset();
                        }
                        failure
                    }
                }
            }
        };
        if failure == Failure::Cancelled {
            return Err(RunEnd::Stopped);
        }
        pending = next_step(ctx, job, file, cancel, &mut budget, failure).await?;
    }
}

/// Applies the policy for one failure. Returns a follow-up failure when a link
/// refresh failed, `Ok(None)` to try the transfer again, `Err` to stop.
async fn next_step(
    ctx: &RunContext,
    job: &Job,
    file: &FileTarget,
    cancel: &CancellationToken,
    budget: &mut Budget,
    failure: Failure,
) -> Result<Option<Failure>, RunEnd> {
    let name = file.link().file_name;
    match retry::action_for(&failure) {
        Action::Fail(error) => {
            tracing::warn!(acquisition = %job.acquisition, file = %name, reason = %retry::describe(&failure), "download failed");
            Err(RunEnd::Failed(error))
        }
        Action::Retry { kind, max, delay } => {
            if !budget.allow(kind, max) {
                return Err(RunEnd::Failed(retry::exhausted(&failure)));
            }
            tracing::info!(acquisition = %job.acquisition, file = %name, reason = %retry::describe(&failure), ?delay, "retrying");
            wait(ctx, delay, cancel).await?;
            Ok(None)
        }
        Action::Refresh { max, delay } => {
            if !budget.allow(Kind::Refresh, max) {
                return Err(RunEnd::Failed(retry::exhausted(&failure)));
            }
            tracing::info!(acquisition = %job.acquisition, file = %name, reason = %retry::describe(&failure), "asking for a fresh link");
            wait(ctx, delay, cancel).await?;
            Ok(refresh(ctx, job, file, cancel).await?.err())
        }
    }
}

/// Replaces the file's link with a fresh one from its resolver. The transfer
/// then continues from the bytes already on disk.
async fn refresh(
    ctx: &RunContext,
    job: &Job,
    file: &FileTarget,
    cancel: &CancellationToken,
) -> Result<Result<(), Failure>, RunEnd> {
    let Some(provider) = &job.resolver else {
        return Ok(Err(Failure::NoResolver));
    };
    let Some(resolver) = (ctx.resolvers)(provider) else {
        return Ok(Err(Failure::Refresh(CoreError::unavailable(format!(
            "The provider \"{provider}\" that gave this link is not configured any more."
        )))));
    };
    let current = file.link();
    let refreshed = tokio::select! {
        () = cancel.cancelled() => return Err(RunEnd::Stopped),
        refreshed = resolver.refresh(&current) => refreshed,
    };
    match refreshed {
        Ok(link) => {
            if link.size_bytes.is_some() {
                file.size
                    .store(link.size_bytes.unwrap_or(0), Ordering::Relaxed);
            }
            file.set_link(link);
            Ok(Ok(()))
        }
        Err(error) => Ok(Err(Failure::Refresh(error))),
    }
}

async fn wait(ctx: &RunContext, delay: Duration, cancel: &CancellationToken) -> Result<(), RunEnd> {
    let delay = ctx.delay_override.unwrap_or(delay);
    tokio::select! {
        () = cancel.cancelled() => Err(RunEnd::Stopped),
        () = tokio::time::sleep(delay) => Ok(()),
    }
}
