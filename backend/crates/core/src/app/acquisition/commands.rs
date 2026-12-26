//! What users ask for: pause, resume, cancel, retry, retry placement, remove.
//!
//! Each command changes the stored state first (compare-and-set, so a worker and
//! a user cannot both win, `specs/acquisition.md` rule 9) and only then touches
//! the download client, so a crash in between leaves a state recovery understands.

use super::{
    reactions::current_job,
    supervisor::{Applied, Supervisor},
};
use crate::{
    domain::{
        acquisition::{transition, Acquisition, AcquisitionEvent, AcquisitionState},
        ids::AcquisitionId,
        plan::StepStatus,
        CoreError,
    },
    ports::ClientCommand,
};

/// How often a command is tried again after a worker changed the acquisition
/// at the same moment.
const RACE_RETRIES: usize = 3;

impl Supervisor {
    /// Pauses a download that has not finished. Its job is paused at the client
    /// and its place in the queue is given up until it is resumed.
    pub async fn pause(&self, id: &AcquisitionId) -> Result<Acquisition, CoreError> {
        let (before, after) = self
            .change(id, "paused", AcquisitionEvent::Pause, |_| {})
            .await?;
        if let Some(reference) = current_job(&before) {
            self.control(&reference, ClientCommand::Pause).await;
        }
        Ok(after)
    }

    /// Resumes a paused download. It resolves its links again, so an expired
    /// link is replaced, and continues from the bytes already on disk.
    pub async fn resume(&self, id: &AcquisitionId) -> Result<Acquisition, CoreError> {
        let (_, after) = self
            .change(id, "resumed", AcquisitionEvent::Resume, |a| {
                // A pause during a wait must not keep waiting.
                if let Some(step) = a.plan.current_mut() {
                    if matches!(step.status, StepStatus::Waiting { .. }) {
                        step.status = StepStatus::Pending;
                    }
                }
            })
            .await?;
        self.wake(id);
        Ok(after)
    }

    /// Cancels a download that has not finished and removes what it downloaded.
    pub async fn cancel(&self, id: &AcquisitionId) -> Result<Acquisition, CoreError> {
        let (before, after) = self
            .change(id, "cancelled", AcquisitionEvent::Cancel, |_| {})
            .await?;
        self.cancel_timer(id);
        self.fire_import_hook(id);
        self.remove_all_jobs(&before, true).await;
        self.release_remote(&before).await;
        Ok(after)
    }

    /// Retry only placement when the transfer already finished.
    pub async fn retry(&self, id: &AcquisitionId) -> Result<Acquisition, CoreError> {
        let current = self.load(id).await?;
        if current.state == AcquisitionState::Failed
            && current.plan.download_done()
            && current.files.iter().any(|f| f.tracking.is_some())
        {
            let (_, after) = self
                .change(id, "retried", AcquisitionEvent::RetryPlacement, |a| {
                    for file in &mut a.files {
                        if let Some(tracking) = file.tracking.as_mut() {
                            if tracking.state
                                == crate::domain::acquisition::AcquisitionFileState::Failed
                            {
                                tracking.state =
                                    crate::domain::acquisition::AcquisitionFileState::Downloaded;
                                tracking.error = None;
                                tracking.ticket = None;
                                tracking.import_started_at = None;
                            }
                        }
                    }
                    a.error = None;
                })
                .await?;
            self.wake(id);
            return Ok(after);
        }
        if current.state == AcquisitionState::Failed
            && current.plan.download_done()
            && matches!(current.plan.post().placement, StepStatus::Done)
            && matches!(current.plan.post().import, StepStatus::Failed { .. })
        {
            let (_, after) = self
                .change(id, "retried", AcquisitionEvent::RetryImport, |a| {
                    a.plan.post_mut().import = StepStatus::Pending;
                    a.error = None;
                })
                .await?;
            self.wake(id);
            return Ok(after);
        }
        if current.state == AcquisitionState::Failed
            && current.plan.download_done()
            && matches!(current.plan.post().placement, StepStatus::Failed { .. })
        {
            return self.retry_placement(id).await;
        }
        let (_, after) = self
            .change(id, "retried", AcquisitionEvent::Retry, |a| {
                a.plan.restart();
                a.error = None;
            })
            .await?;
        self.wake(id);
        Ok(after)
    }

    /// Runs placement again for a download whose files are on disk but could not
    /// be placed. Nothing is downloaded again.
    pub async fn retry_placement(&self, id: &AcquisitionId) -> Result<Acquisition, CoreError> {
        let current = self.load(id).await?;
        if current.state == AcquisitionState::Failed
            && current.plan.download_done()
            && current.files.iter().any(|file| file.tracking.is_some())
        {
            let (_, after) = self
                .change(id, "retried", AcquisitionEvent::RetryPlacement, |a| {
                    for file in &mut a.files {
                        if let Some(tracking) = file.tracking.as_mut() {
                            if tracking.state
                                == crate::domain::acquisition::AcquisitionFileState::Failed
                            {
                                tracking.state =
                                    crate::domain::acquisition::AcquisitionFileState::Downloaded;
                                tracking.error = None;
                                tracking.ticket = None;
                                tracking.import_started_at = None;
                            }
                        }
                    }
                    a.error = None;
                })
                .await?;
            self.wake(id);
            return Ok(after);
        }
        let placement_failed = matches!(current.plan.post().placement, StepStatus::Failed { .. });
        if !(current.plan.download_done() && placement_failed) {
            return Err(CoreError::invalid(
                "Only a download whose files could not be placed can retry placement.",
            ));
        }
        let (_, after) = self
            .change(id, "retried", AcquisitionEvent::RetryPlacement, |a| {
                a.plan.post_mut().placement = StepStatus::Pending;
                a.error = None;
            })
            .await?;
        self.wake(id);
        Ok(after)
    }

    /// Persists user conflict decisions (`overwrite` or `skip`) and resumes
    /// placement without re-downloading the files.
    pub async fn resolve_conflicts(
        &self,
        id: &AcquisitionId,
        decisions: std::collections::BTreeMap<String, crate::domain::plan::ConflictResolution>,
    ) -> Result<Acquisition, CoreError> {
        if decisions.is_empty() {
            return Err(CoreError::invalid(
                "Provide at least one conflict resolution decision.",
            ));
        }
        for name in decisions.keys() {
            if name.is_empty() || name.len() > 4096 || name.contains('\0') {
                return Err(CoreError::invalid("Invalid acquisition file name."));
            }
        }
        let current = self.load(id).await?;
        let has_failed_tracked = current.files.iter().any(|f| {
            f.tracking
                .as_ref()
                .is_some_and(|t| t.selected && t.ready && t.state == crate::domain::acquisition::AcquisitionFileState::Failed)
        });
        if current.state == AcquisitionState::Failed && current.plan.download_done() {
            let decisions_clone = decisions.clone();
            let (_, after) = self
                .change(id, "resolved", AcquisitionEvent::RetryPlacement, |a| {
                    for (name, resolution) in &decisions_clone {
                        a.plan
                            .post_mut()
                            .conflict_resolutions
                            .insert(name.clone(), *resolution);
                    }
                    for file in &mut a.files {
                        if let Some(tracking) = file.tracking.as_mut() {
                            if tracking.state
                                == crate::domain::acquisition::AcquisitionFileState::Failed
                                && decisions_clone.contains_key(&file.name)
                            {
                                tracking.state =
                                    crate::domain::acquisition::AcquisitionFileState::Downloaded;
                                tracking.error = None;
                                tracking.ticket = None;
                                tracking.import_started_at = None;
                            }
                        }
                    }
                    a.plan.post_mut().placement = StepStatus::Pending;
                    a.error = None;
                })
                .await?;
            self.wake(id);
            return Ok(after);
        }
        if matches!(
            current.state,
            AcquisitionState::Downloading | AcquisitionState::Placing
        ) && has_failed_tracked
        {
            let lock = self.file_lock(id);
            let _guard = lock.lock().await;
            let latest = self.load(id).await?;
            let applied = self
                .save_same_state(&latest, |a| {
                    for (name, resolution) in &decisions {
                        a.plan
                            .post_mut()
                            .conflict_resolutions
                            .insert(name.clone(), *resolution);
                    }
                    for file in &mut a.files {
                        if let Some(tracking) = file.tracking.as_mut() {
                            if tracking.state
                                == crate::domain::acquisition::AcquisitionFileState::Failed
                                && decisions.contains_key(&file.name)
                            {
                                tracking.state =
                                    crate::domain::acquisition::AcquisitionFileState::Downloaded;
                                tracking.error = None;
                                tracking.ticket = None;
                                tracking.import_started_at = None;
                            }
                        }
                    }
                    a.error = None;
                })
                .await?;
            return match applied {
                Applied::Saved(after) => {
                    self.wake(id);
                    Ok(*after)
                }
                Applied::Lost { .. } => Err(CoreError::transient(
                    "This download keeps changing. Try again in a moment.",
                )),
            };
        }
        Err(CoreError::invalid(
            "Only a download waiting on a file conflict can resolve conflicts.",
        ))
    }

    /// Removes a download from the list. One that is still running is stopped
    /// first: the client ends the transfer before anything is deleted
    /// (bug B-ACQ-17). A completed download's files are left alone.
    pub async fn remove(&self, id: &AcquisitionId) -> Result<(), CoreError> {
        // The download can finish between the load and the cancel. Then there is
        // nothing left to stop, so look again instead of answering `Invalid`.
        let mut to_clean = None;
        for _ in 0..RACE_RETRIES {
            let current = self.load(id).await?;
            if current.state.is_finished() {
                to_clean = Some(current);
                break;
            }
            match self
                .change(id, "removed", AcquisitionEvent::Cancel, |_| {})
                .await
            {
                Ok((before, _)) => {
                    to_clean = Some(before);
                    break;
                }
                Err(error) if error.class() == &crate::domain::ErrorClass::Invalid => {}
                Err(error) => return Err(error),
            }
        }
        let to_clean = to_clean.ok_or_else(|| {
            CoreError::transient("This download keeps changing. Try again in a moment.")
        })?;
        let file_lock = self.file_lock(id);
        let _file_guard = file_lock.lock().await;
        let latest = self.load(id).await?;
        let expected = if to_clean.state.is_finished() {
            to_clean.state
        } else {
            AcquisitionState::Cancelled
        };
        if latest.state != expected {
            return Err(CoreError::transient(
                "This download changed while being removed. Try again.",
            ));
        }
        if to_clean.state != AcquisitionState::Completed {
            self.remove_all_jobs(&to_clean, true).await;
        } else if !self.placement.has_symlink_dependency(&to_clean).await {
            self.remove_engine_staging(&to_clean).await;
        }
        self.release_remote(&to_clean).await;
        self.repo.delete(id).await?;
        self.progress.forget(id);
        self.cancel_timer(id);
        self.publish_removed(id);
        Ok(())
    }

    /// Applies `event` to the stored acquisition. Returns the acquisition as it
    /// was and as it is now. A request the state does not allow is `Invalid`,
    /// with a message that says what state the download is in.
    async fn change(
        &self,
        id: &AcquisitionId,
        verb: &str,
        event: AcquisitionEvent,
        edit: impl Fn(&mut Acquisition),
    ) -> Result<(Acquisition, Acquisition), CoreError> {
        let lock = self.file_lock(id);
        let _guard = lock.lock().await;
        for _ in 0..RACE_RETRIES {
            let before = self.load(id).await?;
            if transition(before.state, event).is_err() {
                return Err(CoreError::invalid(format!(
                    "A download that is {} cannot be {verb}.",
                    state_words(before.state)
                )));
            }
            if let Applied::Saved(after) = self.apply(&before, event, &edit).await? {
                return Ok((before, *after));
            }
        }
        Err(CoreError::transient(
            "This download keeps changing. Try again in a moment.",
        ))
    }
}

fn state_words(state: AcquisitionState) -> &'static str {
    match state {
        AcquisitionState::Queued => "queued",
        AcquisitionState::Resolving => "starting",
        AcquisitionState::Downloading => "downloading",
        AcquisitionState::Placing => "being placed",
        AcquisitionState::Importing => "being imported",
        AcquisitionState::Completed => "completed",
        AcquisitionState::Paused => "paused",
        AcquisitionState::Waiting => "waiting to retry",
        AcquisitionState::Failed => "failed",
        AcquisitionState::Cancelled => "cancelled",
    }
}
