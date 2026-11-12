//! The task supervisor: the only place background tasks are started.
//!
//! Every task receives a cancellation token that fires when shutdown begins, and
//! its end is logged, whether it finished, failed, panicked or was aborted.

use std::{future::Future, time::Duration};

use flasharr_core::domain::CoreError;
use tokio_util::{sync::CancellationToken, task::TaskTracker};

/// Starts background tasks and stops them on shutdown. Cheap to clone; clones
/// share the same tasks and the same shutdown signal.
#[derive(Debug, Clone, Default)]
pub struct TaskSupervisor {
    shutdown: CancellationToken,
    tracker: TaskTracker,
}

impl TaskSupervisor {
    /// A supervisor with no tasks.
    pub fn new() -> Self {
        Self::default()
    }

    /// A token cancelled when shutdown begins, for work that is not a task of
    /// its own, such as an open WebSocket connection.
    pub fn shutdown_token(&self) -> CancellationToken {
        self.shutdown.child_token()
    }

    /// Starts a named background task. The task must return when its token is
    /// cancelled. Its result is logged; a panic is logged and does not spread.
    pub fn spawn<F, Fut>(&self, name: &'static str, task: F)
    where
        F: FnOnce(CancellationToken) -> Fut,
        Fut: Future<Output = Result<(), CoreError>> + Send + 'static,
    {
        let inner = tokio::spawn(task(self.shutdown.child_token()));
        self.tracker.spawn(async move {
            match inner.await {
                Ok(Ok(())) => tracing::info!(task = name, "background task finished"),
                Ok(Err(error)) => tracing::error!(task = name, %error, "background task failed"),
                Err(join) if join.is_panic() => {
                    tracing::error!(task = name, "background task panicked");
                }
                Err(_) => tracing::warn!(task = name, "background task was aborted"),
            }
        });
    }

    /// How many tasks are still running.
    pub fn running(&self) -> usize {
        self.tracker.len()
    }

    /// Signals every task to stop, without waiting.
    pub fn begin_shutdown(&self) {
        self.shutdown.cancel();
    }

    /// Signals every task to stop and waits up to `timeout` for them.
    /// Returns `true` when all of them stopped in time.
    pub async fn shutdown(&self, timeout: Duration) -> bool {
        self.shutdown.cancel();
        self.tracker.close();
        let finished = tokio::time::timeout(timeout, self.tracker.wait())
            .await
            .is_ok();
        if !finished {
            tracing::warn!(
                remaining = self.tracker.len(),
                "background tasks did not stop in time"
            );
        }
        finished
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    };

    use super::*;

    #[tokio::test]
    async fn tasks_get_a_token_that_fires_on_shutdown() {
        let supervisor = TaskSupervisor::new();
        let stopped = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&stopped);
        supervisor.spawn("waits-for-shutdown", move |token| async move {
            token.cancelled().await;
            flag.store(true, Ordering::SeqCst);
            Ok(())
        });
        assert_eq!(supervisor.running(), 1);
        assert!(supervisor.shutdown(Duration::from_secs(2)).await);
        assert!(stopped.load(Ordering::SeqCst));
        assert_eq!(supervisor.running(), 0);
    }

    #[tokio::test]
    async fn shutdown_reports_tasks_that_ignore_the_token() {
        let supervisor = TaskSupervisor::new();
        supervisor.spawn("stubborn", |_token| async move {
            tokio::time::sleep(Duration::from_secs(30)).await;
            Ok(())
        });
        assert!(!supervisor.shutdown(Duration::from_millis(50)).await);
    }

    #[tokio::test]
    async fn a_failing_or_panicking_task_does_not_affect_the_others() {
        let supervisor = TaskSupervisor::new();
        supervisor.spawn("fails", |_token| async move {
            Err(CoreError::permanent("boom"))
        });
        supervisor.spawn("panics", |_token| async move {
            if true {
                panic!("deliberate test panic");
            }
            Ok(())
        });
        let survivor = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&survivor);
        supervisor.spawn("survives", move |token| async move {
            token.cancelled().await;
            flag.store(true, Ordering::SeqCst);
            Ok(())
        });
        assert!(supervisor.shutdown(Duration::from_secs(2)).await);
        assert!(survivor.load(Ordering::SeqCst));
    }

    #[tokio::test]
    async fn clones_share_the_shutdown_signal() {
        let supervisor = TaskSupervisor::new();
        let token = supervisor.clone().shutdown_token();
        supervisor.begin_shutdown();
        assert!(token.is_cancelled());
    }
}
