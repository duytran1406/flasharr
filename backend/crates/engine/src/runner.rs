//! Runs one job: every file in order, with retries, link refresh and backoff.
//!
//! Retries happen here, inside the engine, with the policy of `retry.rs`. Only
//! when that policy gives up does the job end `Errored`, with an error class the
//! acquisition supervisor uses to wait, try another plan step, or fail.

use std::{sync::atomic::Ordering, sync::Arc, time::Duration};

use flasharr_core::{
    domain::{ids::ProviderId, CoreError},
    ports::LinkResolver,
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
    for file in &job.files {
        if let Err(end) = run_file(ctx, job, file, cancel).await {
            return end;
        }
    }
    RunEnd::Finished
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
