//! What the supervisor does about a failed step, and the clean-up after an
//! acquisition ends: stopping jobs and releasing what a resolver created remotely.

use std::time::Duration;

use super::{
    failure::{react, Reaction},
    supervisor::{Applied, Supervisor},
};
use crate::{
    domain::{
        acquisition::{Acquisition, AcquisitionEvent, AcquisitionState},
        plan::{Executor, StepStatus},
        CoreError, ErrorClass,
    },
    ports::{ClientCommand, ClientRef},
};

impl Supervisor {
    /// A step of the current plan failed with `error`. Decides, by the error's
    /// class, whether to wait and retry, start the next step, or fail.
    ///
    /// Returns `true` when the acquisition is ready for more work right away
    /// (the next step was started).
    pub(super) async fn step_failed(
        &self,
        acquisition: Acquisition,
        error: CoreError,
    ) -> Result<bool, CoreError> {
        let attempts = acquisition.plan.current().map_or(0, |step| step.attempts);
        let reaction = if error.class() == &ErrorClass::Auth && torrent_auth_fallback(&acquisition)
        {
            self.mark_provider_unhealthy(&acquisition, &error);
            Reaction::NextStep
        } else {
            react(
                error.class(),
                attempts,
                acquisition.plan.has_next(),
                &self.config.retry,
            )
        };
        tracing::warn!(
            acquisition = %acquisition.id,
            class = ?error.class(),
            ?reaction,
            %error,
            "a download step failed"
        );
        match reaction {
            Reaction::RetryAfter(delay) => self.retry_later(acquisition, error, delay).await,
            Reaction::NextStep => self.start_next_step(acquisition, &error).await,
            Reaction::Fail => self.fail(acquisition, error).await,
        }
    }

    async fn retry_later(
        &self,
        acquisition: Acquisition,
        error: CoreError,
        delay: Duration,
    ) -> Result<bool, CoreError> {
        let attempts = acquisition.plan.current().map_or(0, |step| step.attempts);
        let until = self.after(delay + self.jitter_for(&acquisition.id, attempts));
        let reason = error.message().to_owned();
        let applied = self
            .apply(&acquisition, AcquisitionEvent::RetryLater, |a| {
                if let Some(step) = a.plan.current_mut() {
                    step.attempts += 1;
                    step.status = StepStatus::Waiting { until, reason };
                }
                a.error = Some(error);
            })
            .await?;
        if matches!(applied, Applied::Saved(_)) {
            self.schedule(&acquisition.id, until);
        }
        Ok(false)
    }

    async fn start_next_step(
        &self,
        acquisition: Acquisition,
        error: &CoreError,
    ) -> Result<bool, CoreError> {
        self.release_remote(&acquisition).await;
        self.progress.forget(&acquisition.id);
        let reason = error.message().to_owned();
        let applied = self
            .apply(&acquisition, AcquisitionEvent::NextStep, |a| {
                a.plan.advance(&reason);
                a.progress = None;
                a.files.clear();
                a.error = None;
            })
            .await?;
        Ok(matches!(applied, Applied::Saved(_)))
    }

    async fn fail(&self, acquisition: Acquisition, error: CoreError) -> Result<bool, CoreError> {
        if error.class() == &ErrorClass::Auth {
            self.mark_provider_unhealthy(&acquisition, &error);
        }
        let reason = error.message().to_owned();
        self.apply(&acquisition, AcquisitionEvent::Fail, |a| {
            if let Some(step) = a.plan.current_mut() {
                step.status = StepStatus::Failed { reason };
            }
            a.error = Some(error);
        })
        .await?;
        Ok(false)
    }

    /// Credentials were refused: tell the interface now instead of at the next
    /// scheduled health check.
    fn mark_provider_unhealthy(&self, acquisition: &Acquisition, error: &CoreError) {
        if let Some(Executor::Engine { resolver, .. }) =
            acquisition.plan.current().map(|step| &step.executor)
        {
            self.publish_provider_unhealthy(resolver.as_str(), error.message());
        }
    }

    // ---- clean-up -------------------------------------------------------------

    /// A job exists at a client that the acquisition no longer wants: the state
    /// changed while the job was being submitted. Stop it the way the new state
    /// asks.
    pub(super) async fn reconcile_orphan(
        &self,
        id: &crate::domain::ids::AcquisitionId,
        reference: &ClientRef,
        actual: AcquisitionState,
    ) {
        match actual {
            AcquisitionState::Paused => self.control(reference, ClientCommand::Pause).await,
            AcquisitionState::Cancelled | AcquisitionState::Failed => {
                self.control(reference, ClientCommand::Remove { delete_files: true })
                    .await;
            }
            _ => {}
        }
        tracing::debug!(acquisition = %id, ?actual, "a job was submitted while the download changed");
    }

    /// Sends a command to a client. A job the client no longer has is fine.
    pub(super) async fn control(&self, reference: &ClientRef, command: ClientCommand) {
        let Some(client) = self.providers.client(&reference.client) else {
            return;
        };
        match client.control(reference, command).await {
            Ok(()) => {}
            Err(error) if error.class() == &ErrorClass::NotFound => {}
            Err(error) => {
                tracing::warn!(client = %reference.client, ?command, %error, "a download client refused a command");
            }
        }
    }

    /// Stops the current step's job. `delete_files` also removes what it
    /// downloaded so far; the client stops the transfer before removing anything.
    pub(super) async fn remove_job(&self, acquisition: &Acquisition, delete_files: bool) {
        if let Some(reference) = current_job(acquisition) {
            self.control(&reference, ClientCommand::Remove { delete_files })
                .await;
        }
    }

    /// Removes jobs across every plan step. When `delete_files` is true and an
    /// `Executor::Engine` step has no `remote_id` (e.g. failed or restarted
    /// before recording one), falls back to the acquisition's staging folder id
    /// so orphaned files under `download_root/<id>/` are cleaned up.
    pub(super) async fn remove_all_jobs(&self, acquisition: &Acquisition, delete_files: bool) {
        let mut targets: Vec<ClientRef> = Vec::new();
        let may_have_staging = !matches!(acquisition.state, AcquisitionState::Queued)
            || !acquisition.files.is_empty()
            || acquisition
                .plan
                .steps()
                .iter()
                .any(|step| step.content_path.is_some());
        for step in acquisition.plan.steps() {
            let client = match &step.executor {
                Executor::Engine { client, .. } | Executor::External { client } => client,
            };
            let remote_id = match (&step.remote_id, &step.executor) {
                (Some(rid), _) => Some(rid.clone()),
                (None, Executor::Engine { .. }) if delete_files && may_have_staging => {
                    Some(super::labels::job_folder(&acquisition.id))
                }
                (None, Executor::External { .. }) => acquisition
                    .locator
                    .info_hash()
                    .map(|hash| hash.as_str().to_owned()),
                _ => None,
            };
            if let Some(remote_id) = remote_id {
                let reference = ClientRef {
                    client: client.clone(),
                    remote_id,
                };
                if !targets.contains(&reference) {
                    targets.push(reference);
                }
            }
        }
        for reference in targets {
            self.control(&reference, ClientCommand::Remove { delete_files })
                .await;
        }
    }

    /// Cleans up internal engine staging folders (and stops any active seeding)
    /// for a completed acquisition without touching external torrent clients.
    pub(super) async fn remove_engine_staging(&self, acquisition: &Acquisition) {
        let mut targets: Vec<ClientRef> = Vec::new();
        for step in acquisition.plan.steps() {
            if let Executor::Engine { client, .. } = &step.executor {
                let remote_id = step
                    .remote_id
                    .clone()
                    .unwrap_or_else(|| super::labels::job_folder(&acquisition.id));
                let reference = ClientRef {
                    client: client.clone(),
                    remote_id,
                };
                if !targets.contains(&reference) {
                    targets.push(reference);
                }
            }
        }
        for reference in targets {
            self.control(&reference, ClientCommand::Remove { delete_files: true })
                .await;
        }
    }

    /// Asks the current step's resolver to remove anything it created remotely.
    pub(super) async fn release_remote(&self, acquisition: &Acquisition) {
        let Some(Executor::Engine { resolver, .. }) =
            acquisition.plan.current().map(|step| &step.executor)
        else {
            return;
        };
        let Some(resolver) = self.providers.resolver(resolver) else {
            return;
        };
        if let Err(error) = resolver.release(&acquisition.locator).await {
            tracing::warn!(acquisition = %acquisition.id, %error, "could not release a remote item");
        }
    }

    /// The acquisition is complete: the files are placed, so an internal
    /// engine job and any remote item are no longer needed. External torrent
    /// clients (e.g. qBittorrent) keep the torrent so seeding continues safely.
    pub(super) async fn after_completed(&self, acquisition: &Acquisition) {
        let is_external = matches!(
            acquisition.plan.current().map(|step| &step.executor),
            Some(Executor::External { .. })
        );
        if !is_external {
            self.remove_job(acquisition, false).await;
        }
        self.release_remote(acquisition).await;
    }
}

/// ADR 0009: a torrent resolver's authentication failure may use its external fallback.
fn torrent_auth_fallback(acquisition: &Acquisition) -> bool {
    matches!(
        acquisition.locator,
        crate::domain::locator::Locator::Torrent { .. }
    ) && matches!(
        acquisition.plan.current().map(|step| &step.executor),
        Some(Executor::Engine { .. })
    ) && matches!(
        acquisition
            .plan
            .steps()
            .get(acquisition.plan.current_index() + 1)
            .map(|step| &step.executor),
        Some(Executor::External { .. })
    )
}

/// The client's handle for the current step's job, once the client accepted one.
pub(super) fn current_job(acquisition: &Acquisition) -> Option<ClientRef> {
    let step = acquisition.plan.current()?;
    let client = match &step.executor {
        Executor::Engine { client, .. } | Executor::External { client } => client,
    };
    Some(ClientRef {
        client: client.clone(),
        remote_id: step.remote_id.clone()?,
    })
}
