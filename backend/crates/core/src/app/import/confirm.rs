//! Polling Sonarr or Radarr until an import is confirmed, rejected or timed out.
//!
//! [`decide`] is the pure state machine: given the last status, the start time
//! and now, it says whether to stop or when to ask again. [`ImportConfirmer`]
//! carries it out for one ticket.

use std::time::Duration;

use tokio::sync::watch;

use crate::{
    domain::time::Timestamp,
    ports::{Clock, ImportStatus, ImportTicket, LibraryManager},
};

/// How often to ask the library manager for an update (spec rule 42).
pub const POLL_INTERVAL_MS: i64 = 8_000;

/// The hard deadline, counted from the first request (spec rule 43).
pub const DEADLINE_MS: i64 = 600_000;

/// What the pure decision function resolved to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    /// Keep waiting; the next poll is due at the given time.
    Continue { next_poll_at: Timestamp },
    /// The library manager confirmed the import.
    Confirmed,
    /// The library manager refused the import. The message is shown to the user.
    Rejected { message: String },
    /// The deadline elapsed before the manager answered.
    TimedOut,
}

/// The input the pure function takes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PollInput {
    pub status: ImportStatus,
    /// When the import was first requested. Not reset by a restart.
    pub started_at: Timestamp,
    pub now: Timestamp,
    /// Polls made so far, including this one. Does not affect the decision.
    pub attempts: u32,
}

/// Pure: given the last poll result, decide whether to stop or ask again.
///
/// A status of `Imported` or `Failed` wins over the deadline, so a manager that
/// answers on the last poll is still believed. The deadline is counted from
/// `started_at`, so a restart past it times out on its first poll rather than
/// restarting the 10 minutes (spec rule 54 resumes, it does not reset).
pub fn decide(input: &PollInput) -> Decision {
    match &input.status {
        ImportStatus::Imported => return Decision::Confirmed,
        ImportStatus::Failed { message } => {
            return Decision::Rejected {
                message: message.clone(),
            }
        }
        ImportStatus::Pending => {}
    }
    let elapsed = input.now.millis().saturating_sub(input.started_at.millis());
    if elapsed >= DEADLINE_MS {
        return Decision::TimedOut;
    }
    Decision::Continue {
        next_poll_at: input
            .now
            .plus_millis(POLL_INTERVAL_MS.min(DEADLINE_MS - elapsed)),
    }
}

/// Asks the library manager about one ticket and hands the answer to [`decide`].
pub struct ImportConfirmer<'a> {
    manager: &'a dyn LibraryManager,
    clock: &'a dyn Clock,
    started_at: Timestamp,
}

impl<'a> ImportConfirmer<'a> {
    /// `started_at` is when the import was first requested; a restart passes the
    /// stored value so the deadline is not restarted.
    pub fn new(
        manager: &'a dyn LibraryManager,
        clock: &'a dyn Clock,
        started_at: Timestamp,
    ) -> Self {
        Self {
            manager,
            clock,
            started_at,
        }
    }

    /// One poll. Returns the decision and the new attempt count.
    ///
    /// A failed status check does not lose the ticket: it is logged and treated
    /// as `Pending`, so polling continues (spec rule 43).
    pub async fn poll_once(&self, ticket: &ImportTicket, attempts: u32) -> (Decision, u32) {
        let status = match self.manager.import_status(ticket).await {
            Ok(status) => status,
            Err(error) => {
                tracing::warn!(ticket = %ticket.0, %error, "import status check failed; will retry");
                ImportStatus::Pending
            }
        };
        let input = PollInput {
            status,
            started_at: self.started_at,
            now: self.clock.now(),
            attempts,
        };
        (decide(&input), attempts.saturating_add(1))
    }
}

/// The sender half of a hook signal: a library manager told us it imported
/// something, so poll now instead of waiting for the timer.
pub type HookTx = watch::Sender<u32>;

/// The receiving half. Cloned per running import.
pub type HookRx = watch::Receiver<u32>;

/// A linked hook pair.
pub fn hook_channel() -> (HookTx, HookRx) {
    watch::channel(0)
}

/// Waits until `next_poll_at`, or until a hook signal arrives.
///
/// With no hook (`None`) or a closed channel this is a plain sleep.
pub async fn wait_until(next_poll_at: Timestamp, clock: &dyn Clock, hook: Option<&mut HookRx>) {
    let now = clock.now();
    let delay_ms = next_poll_at.millis().saturating_sub(now.millis()).max(0);
    let sleep = tokio::time::sleep(Duration::from_millis(delay_ms.unsigned_abs()));
    tokio::pin!(sleep);
    match hook {
        Some(hook) => {
            tokio::select! {
                () = &mut sleep => {}
                result = hook.changed() => {
                    if result.is_err() {
                        sleep.await;
                    }
                }
            }
        }
        None => sleep.await,
    }
}
