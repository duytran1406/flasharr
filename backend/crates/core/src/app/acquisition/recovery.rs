//! Picking up where a restart left off (`specs/acquisition.md` rules 36 to 39).
//!
//! At start the supervisor reads every unfinished acquisition and asks each
//! download client what jobs it still holds, then decides per acquisition:
//! continue, resubmit, or leave alone. The decision is a pure function of the
//! stored state and what the client reports, so every combination is a test.
//!
//! The legacy code failed every `WAITING` task on restart and never resumed the
//! remote jobs it kept (rules 38 and 39). Here `Waiting` stays waiting, and a job
//! the client no longer has is submitted again; the engine continues from the
//! partial file on disk.

use std::collections::HashMap;

use super::supervisor::{Applied, Supervisor};
use crate::{
    domain::{
        acquisition::{Acquisition, AcquisitionEvent, AcquisitionState},
        ids::AcquisitionId,
        plan::{Executor, StepStatus},
        CoreError,
    },
    ports::{AcquisitionFilter, ClientItem, PageRequest},
};

/// The states that still have work to do or wait for.
pub const UNFINISHED: [AcquisitionState; 7] = [
    AcquisitionState::Queued,
    AcquisitionState::Resolving,
    AcquisitionState::Downloading,
    AcquisitionState::Placing,
    AcquisitionState::Importing,
    AcquisitionState::Paused,
    AcquisitionState::Waiting,
];

/// How many acquisitions are read per page at start.
const PAGE: u32 = 200;
/// Maximum initial stagger applied when resubmitting recovered downloads.
const MAX_RECOVERY_STAGGER: std::time::Duration = std::time::Duration::from_secs(30);

/// What to do with one unfinished acquisition at start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Recovery {
    /// Nothing to do now.
    Leave,
    /// Run its next step: start it, resolve and submit it, or place its files.
    Advance,
    /// The client has its job: treat what the client reports as a fresh event.
    FollowClient,
    /// A download the client no longer has: submit it again, now.
    ResubmitNow,
    /// Keep waiting until the stored retry time.
    KeepWaiting,
}

/// Decides what to do with an acquisition in `state`, given the job its client
/// holds for it, if any.
pub fn decide(state: AcquisitionState, job: Option<&ClientItem>) -> Recovery {
    use AcquisitionState as S;
    match (state, job) {
        (S::Queued | S::Placing | S::Importing, _) | (S::Resolving, None) => Recovery::Advance,
        (S::Resolving | S::Downloading | S::Paused, Some(_)) => Recovery::FollowClient,
        (S::Downloading, None) => Recovery::ResubmitNow,
        (S::Waiting, _) => Recovery::KeepWaiting,
        // A paused download without a job stays paused until the user resumes it.
        (S::Paused | S::Completed | S::Failed | S::Cancelled, _) => Recovery::Leave,
    }
}

/// What recovery found and did, for the log.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RecoveryReport {
    pub examined: usize,
    pub advanced: usize,
    pub followed: usize,
    pub resubmitted: usize,
    pub waiting: usize,
    /// Acquisitions whose client could not be asked; they were left as they are.
    pub skipped: usize,
    /// Set when the store holds a row the code does not understand.
    pub unreadable: Option<String>,
}

impl Supervisor {
    /// Reads the unfinished acquisitions and continues each one. Called once,
    /// after the supervisor subscribed to its clients.
    pub async fn recover(&self) -> Result<RecoveryReport, CoreError> {
        let mut report = RecoveryReport {
            unreadable: self.scan_for_unreadable_rows().await,
            ..RecoveryReport::default()
        };
        let (jobs, unreachable) = self.collect_jobs().await;
        let mut resubmit_index = 0usize;
        for acquisition in self.list_unfinished().await? {
            report.examined += 1;
            if acquisition.state != AcquisitionState::Importing
                && is_bound_to(&acquisition, &unreachable)
            {
                report.skipped += 1;
                continue;
            }
            let job = jobs.get(&acquisition.id);
            self.recover_one(acquisition, job, &mut resubmit_index, &mut report)
                .await?;
        }
        // Waits that are already over, such as a download resubmitted just now.
        self.tick().await?;
        Ok(report)
    }

    async fn recover_one(
        &self,
        acquisition: Acquisition,
        job: Option<&ClientItem>,
        resubmit_index: &mut usize,
        report: &mut RecoveryReport,
    ) -> Result<(), CoreError> {
        let id = acquisition.id.clone();
        match decide(acquisition.state, job) {
            Recovery::Leave => {}
            Recovery::Advance => {
                report.advanced += 1;
                self.wake(&id);
            }
            Recovery::FollowClient => {
                report.followed += 1;
                if let Some(item) = job {
                    self.on_client_item(item.clone()).await?;
                }
                // A job adopted in `Resolving` may need its next step too.
                self.wake(&id);
            }
            Recovery::ResubmitNow => {
                report.resubmitted += 1;
                let offset = self
                    .config
                    .recovery_stagger
                    .saturating_mul(u32::try_from(*resubmit_index).unwrap_or(u32::MAX))
                    .min(MAX_RECOVERY_STAGGER);
                *resubmit_index += 1;
                self.wait_until(
                    acquisition,
                    self.after(offset),
                    "The download was interrupted by a restart.",
                )
                .await?;
            }
            Recovery::KeepWaiting => {
                report.waiting += 1;
                let until = match acquisition.plan.current().map(|step| &step.status) {
                    Some(StepStatus::Waiting { until, .. }) => *until,
                    _ => self.now(),
                };
                self.schedule(&id, until);
            }
        }
        Ok(())
    }

    /// Moves a running download to `Waiting` with a retry due at `until`. This is
    /// not a failure, so the step's failure count stays as it is.
    async fn wait_until(
        &self,
        acquisition: Acquisition,
        until: crate::domain::Timestamp,
        reason: &str,
    ) -> Result<(), CoreError> {
        let reason = reason.to_owned();
        let applied = self
            .apply(&acquisition, AcquisitionEvent::RetryLater, |a| {
                if let Some(step) = a.plan.current_mut() {
                    step.status = StepStatus::Waiting { until, reason };
                }
            })
            .await?;
        if matches!(applied, Applied::Saved(_)) {
            self.schedule(&acquisition.id, until);
        }
        Ok(())
    }

    /// Every job every client holds, by acquisition, and the clients that could
    /// not be asked.
    async fn collect_jobs(
        &self,
    ) -> (
        HashMap<AcquisitionId, ClientItem>,
        Vec<crate::domain::ids::ClientId>,
    ) {
        let mut jobs = HashMap::new();
        let mut unreachable = Vec::new();
        for client in self.providers.clients() {
            match client.snapshot().await {
                Ok(items) => {
                    for item in items {
                        if let Some(id) = item.acquisition.clone() {
                            jobs.insert(id, item);
                        }
                    }
                }
                Err(error) => {
                    tracing::warn!(client = %client.id(), %error, "could not ask a download client what it holds");
                    unreachable.push(client.id());
                }
            }
        }
        (jobs, unreachable)
    }

    async fn list_unfinished(&self) -> Result<Vec<Acquisition>, CoreError> {
        let filter = AcquisitionFilter {
            states: UNFINISHED.to_vec(),
            ..AcquisitionFilter::default()
        };
        let mut found = Vec::new();
        let mut cursor = None;
        loop {
            let page = PageRequest {
                limit: PAGE,
                cursor: cursor.take(),
            };
            let (mut items, next) = self.repo.list(&filter, &page).await?;
            found.append(&mut items);
            match next {
                Some(next) => cursor = Some(next),
                None => return Ok(found),
            }
        }
    }

    /// Reads every row without a state filter. The store refuses a row whose
    /// state it does not know, naming the row; such a row is reported once here
    /// and never restarted, because the filtered list above skips it.
    async fn scan_for_unreadable_rows(&self) -> Option<String> {
        let mut cursor = None;
        loop {
            let page = PageRequest {
                limit: PAGE,
                cursor: cursor.take(),
            };
            match self.repo.list(&AcquisitionFilter::default(), &page).await {
                Ok((_, Some(next))) => cursor = Some(next),
                Ok((_, None)) => return None,
                Err(error) => {
                    tracing::error!(
                        %error,
                        "a stored download has a state this version does not know; it is left alone"
                    );
                    return Some(error.message().to_owned());
                }
            }
        }
    }
}

/// True when the current step of the acquisition runs on one of these clients.
fn is_bound_to(acquisition: &Acquisition, clients: &[crate::domain::ids::ClientId]) -> bool {
    match acquisition.plan.current().map(|step| &step.executor) {
        Some(Executor::Engine { client, .. } | Executor::External { client }) => {
            clients.contains(client)
        }
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        domain::{event::Progress, ids::ClientId},
        ports::{ClientItemState, ClientRef},
    };

    fn job(state: ClientItemState) -> ClientItem {
        ClientItem {
            reference: ClientRef {
                client: ClientId::new("engine").unwrap(),
                remote_id: "a1".into(),
            },
            acquisition: Some(AcquisitionId::new("a1").unwrap()),
            state,
            progress: Progress {
                done_bytes: 0,
                total_bytes: None,
                bytes_per_sec: 0,
            },
            content_path: None,
            files: Vec::new(),
            title: None,
        }
    }

    #[test]
    fn every_state_and_job_combination_has_a_decision() {
        use AcquisitionState as S;
        let running = job(ClientItemState::Downloading);
        let finished = job(ClientItemState::Finished);
        let cases = [
            (S::Queued, None, Recovery::Advance),
            (S::Queued, Some(&running), Recovery::Advance),
            (S::Resolving, None, Recovery::Advance),
            (S::Resolving, Some(&running), Recovery::FollowClient),
            (S::Downloading, Some(&running), Recovery::FollowClient),
            (S::Downloading, Some(&finished), Recovery::FollowClient),
            (S::Downloading, None, Recovery::ResubmitNow),
            (S::Placing, None, Recovery::Advance),
            (S::Placing, Some(&finished), Recovery::Advance),
            (S::Importing, None, Recovery::Advance),
            (S::Paused, None, Recovery::Leave),
            (S::Paused, Some(&running), Recovery::FollowClient),
            (S::Waiting, None, Recovery::KeepWaiting),
            (S::Waiting, Some(&running), Recovery::KeepWaiting),
            (S::Completed, None, Recovery::Leave),
            (S::Failed, Some(&running), Recovery::Leave),
            (S::Cancelled, None, Recovery::Leave),
        ];
        for (state, item, expected) in cases {
            assert_eq!(
                decide(state, item),
                expected,
                "{state:?} with job {}",
                item.is_some()
            );
        }
    }

    #[test]
    fn a_waiting_download_is_never_failed_by_a_restart() {
        // The legacy code failed every WAITING task on restart (rule 38).
        for item in [None, Some(&job(ClientItemState::Queued))] {
            assert_eq!(
                decide(AcquisitionState::Waiting, item),
                Recovery::KeepWaiting
            );
        }
    }
}
