//! What download clients report, and what the supervisor does about it.
//!
//! A client's report is matched to an acquisition by [`ClientItem::acquisition`].
//! What happens depends on the acquisition's own state: the same report means
//! "adopt this job" to an acquisition that is still resolving, "bytes are moving"
//! to one that is downloading, and "make sure it stays paused" to a paused one.

use super::supervisor::{Applied, Supervisor};
use crate::{
    domain::{
        acquisition::{Acquisition, AcquisitionEvent, AcquisitionState},
        event::Progress,
        plan::StepStatus,
        CoreError,
    },
    ports::{ClientCommand, ClientEvent, ClientItem, ClientItemState},
};

/// How often a report is looked at again after a lost compare-and-set.
const RACE_RETRIES: usize = 3;

/// Whether a report has been dealt with.
enum Flow {
    Done,
    /// The acquisition changed under us or moved to a state where the same report
    /// means something else: read it again.
    Again,
}

impl Supervisor {
    /// Applies one event from a download client.
    pub async fn on_client_event(&self, event: ClientEvent) -> Result<(), CoreError> {
        match event {
            ClientEvent::Changed(item) => self.on_client_item(item).await,
            ClientEvent::Removed(reference) => {
                // Our own removals come back here; a job someone removed in the
                // client itself is handled by recovery of that client (M4).
                tracing::debug!(client = %reference.client, "a download client removed a job");
                Ok(())
            }
            ClientEvent::Health { healthy, message } => {
                tracing::info!(healthy, %message, "a download client changed health");
                Ok(())
            }
        }
    }

    /// Applies what a client says about one job.
    pub(super) async fn on_client_item(&self, item: ClientItem) -> Result<(), CoreError> {
        let Some(id) = item.acquisition.clone() else {
            tracing::debug!(client = %item.reference.client, "a client reported a job that is not ours");
            return Ok(());
        };
        let lock = self.file_lock(&id);
        let _guard = lock.lock().await;
        for _ in 0..RACE_RETRIES {
            let Some(acquisition) = self.repo.get(&id).await? else {
                self.progress.forget(&id);
                return Ok(());
            };
            if acquisition.state.is_finished() {
                return Ok(());
            }
            if let Flow::Done = self.handle_item(acquisition, &item).await? {
                return Ok(());
            }
        }
        Ok(())
    }

    async fn handle_item(
        &self,
        acquisition: Acquisition,
        item: &ClientItem,
    ) -> Result<Flow, CoreError> {
        let Some(step) = acquisition.plan.current() else {
            return Ok(Flow::Done);
        };
        let client = match &step.executor {
            crate::domain::plan::Executor::Engine { client, .. }
            | crate::domain::plan::Executor::External { client } => client,
        };
        if client != &item.reference.client
            || step
                .remote_id
                .as_ref()
                .is_some_and(|id| id != &item.reference.remote_id)
        {
            return Ok(Flow::Done);
        }
        match acquisition.state {
            AcquisitionState::Resolving => self.adopt_job(acquisition, item).await,
            AcquisitionState::Downloading => {
                let acquisition = self.merge_file_snapshot(acquisition, item).await?;
                let reported = self.progress.observe(&acquisition.id, item.progress);
                self.download_event(acquisition, item, reported).await
            }
            AcquisitionState::Paused => {
                // A job that keeps running although the user paused it (it was
                // submitted while the pause happened): stop it again.
                if matches!(
                    item.state,
                    ClientItemState::Queued | ClientItemState::Downloading
                ) {
                    self.control(&item.reference, ClientCommand::Pause).await;
                }
                Ok(Flow::Done)
            }
            _ => Ok(Flow::Done),
        }
    }

    /// The client has a job for an acquisition that has not recorded it yet: the
    /// submit succeeded and the process stopped, or the report arrived before
    /// the supervisor wrote it down. Record it and look at the report again.
    async fn adopt_job(
        &self,
        acquisition: Acquisition,
        item: &ClientItem,
    ) -> Result<Flow, CoreError> {
        if matches!(item.state, ClientItemState::Errored { .. }) {
            // A failure from an earlier attempt; the new submit is about to
            // restart the job, and its own reports will say how it goes.
            return Ok(Flow::Done);
        }
        let remote_id = item.reference.remote_id.clone();
        self.apply(&acquisition, AcquisitionEvent::Resolved, |a| {
            if let Some(step) = a.plan.current_mut() {
                step.status = StepStatus::Running;
                step.remote_id = Some(remote_id);
            }
        })
        .await?;
        Ok(Flow::Again)
    }

    async fn download_event(
        &self,
        acquisition: Acquisition,
        item: &ClientItem,
        reported: Option<Progress>,
    ) -> Result<Flow, CoreError> {
        match &item.state {
            ClientItemState::Queued | ClientItemState::Downloading => {
                self.bytes_moving(acquisition, item, reported).await?;
                Ok(Flow::Done)
            }
            ClientItemState::Paused => {
                // The user did not pause this one: let it run.
                self.control(&item.reference, ClientCommand::Resume).await;
                Ok(Flow::Done)
            }
            ClientItemState::Finished => self.download_finished(acquisition, item).await,
            ClientItemState::Errored { message, class } => {
                let error = CoreError::new(class.clone(), message.clone());
                self.step_failed(acquisition, error).await?;
                Ok(Flow::Done)
            }
        }
    }

    /// Progress: publish it, and forget earlier failures once bytes move again.
    async fn bytes_moving(
        &self,
        acquisition: Acquisition,
        item: &ClientItem,
        reported: Option<Progress>,
    ) -> Result<(), CoreError> {
        if let Some(progress) = reported {
            self.publish_progress(&acquisition, Some(progress));
        }
        let stored = acquisition
            .progress
            .map_or(0, |progress| progress.done_bytes);
        let failed_before = acquisition
            .plan
            .current()
            .is_some_and(|step| step.attempts > 0);
        if failed_before && item.progress.done_bytes > stored {
            self.save_same_state(&acquisition, |a| {
                if let Some(step) = a.plan.current_mut() {
                    step.attempts = 0;
                }
            })
            .await?;
        }
        Ok(())
    }

    /// All bytes are on disk: the download step is done, placement is next.
    async fn download_finished(
        &self,
        acquisition: Acquisition,
        item: &ClientItem,
    ) -> Result<Flow, CoreError> {
        let mut last = item.progress;
        if let Some(total) = last.total_bytes {
            last.done_bytes = last.done_bytes.max(total);
        }
        self.progress.observe(
            &acquisition.id,
            Progress {
                bytes_per_sec: 0,
                ..last
            },
        );
        let content_path = item.content_path.clone();
        let applied = self
            .apply(&acquisition, AcquisitionEvent::Downloaded, |a| {
                if let Some(step) = a.plan.current_mut() {
                    step.status = StepStatus::Done;
                    step.attempts = 0;
                    step.content_path = content_path;
                }
                a.error = None;
            })
            .await?;
        match applied {
            Applied::Saved(_) => {
                self.wake(&acquisition.id);
                Ok(Flow::Done)
            }
            Applied::Lost { .. } => Ok(Flow::Again),
        }
    }
}
