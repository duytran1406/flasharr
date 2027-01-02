//! Doing the next thing an acquisition needs: start it, resolve and submit it,
//! or place what it downloaded. Everything else (waiting for bytes, for an
//! import, for a retry time) is reacted to elsewhere.

use std::{sync::Arc, time::Duration};

use super::{
    labels::{default_title, job_folder, title_for_links},
    placement::{Downloaded, PlacementOutcome},
    supervisor::{Applied, Supervisor},
};
use crate::{
    domain::{
        CoreError, ErrorClass,
        acquisition::{Acquisition, AcquisitionEvent, AcquisitionFile, AcquisitionState},
        ids::AcquisitionId,
        plan::{Executor, PlanStep, StepStatus, Transport},
        time::Timestamp,
    },
    ports::{
        ClientCommand, ClientJob, ClientRef, DirectLink, DownloadClient, JobPayload, ResolveOutcome,
    },
};

/// The most states one call to [`Supervisor::advance`] walks through.
const MAX_STEPS: usize = 16;

/// What preparing a step produced.
enum Prepared {
    /// The remote side is still working; ask again after this long.
    Pending(Duration),
    /// Ready to hand to a client.
    Job {
        client: Arc<dyn DownloadClient>,
        job: Box<ClientJob>,
        files: Vec<AcquisitionFile>,
        title: Option<String>,
    },
}

impl Supervisor {
    /// Does what the acquisition needs next, and keeps going while the next
    /// state needs work too. Returns when it reaches a state that waits for
    /// something outside (bytes, an import, a retry time, the user).
    ///
    /// Safe to call at any time and from several places: only one call works on
    /// an acquisition at once, and a call that finds another one running asks it
    /// to look once more.
    pub async fn advance(&self, id: &AcquisitionId) -> Result<(), CoreError> {
        if !self.begin_drive(id) {
            return Ok(());
        }
        let mut result = Ok(());
        loop {
            if let Err(error) = self.advance_loop(id).await {
                result = Err(error);
            }
            if !self.finish_drive(id) {
                break;
            }
        }
        result
    }

    async fn advance_loop(&self, id: &AcquisitionId) -> Result<(), CoreError> {
        for _ in 0..MAX_STEPS {
            let Some(acquisition) = self.repo.get(id).await? else {
                return Ok(());
            };
            let again = match acquisition.state {
                AcquisitionState::Queued => self.start(&acquisition).await?,
                AcquisitionState::Resolving => self.resolve_step(acquisition).await?,
                AcquisitionState::Downloading | AcquisitionState::Placing
                    if matches!(
                        acquisition.plan.current().map(|step| &step.executor),
                        Some(Executor::Engine {
                            transport: Transport::NativeTorrent,
                            ..
                        })
                    ) && acquisition.files.iter().any(|f| f.tracking.is_some()) =>
                {
                    let lock = self.file_lock(id);
                    let _guard = lock.lock().await;
                    if let Some(current) = self.repo.get(id).await? {
                        self.drive_files(current).await?;
                    }
                    false
                }
                AcquisitionState::Placing => self.place_step(acquisition).await?,
                AcquisitionState::Importing => {
                    self.start_import(acquisition.id);
                    false
                }
                _ => false,
            };
            if !again {
                return Ok(());
            }
        }
        Ok(())
    }

    async fn start(&self, acquisition: &Acquisition) -> Result<bool, CoreError> {
        let applied = self
            .apply(acquisition, AcquisitionEvent::Start, |_| {})
            .await?;
        Ok(matches!(applied, Applied::Saved(_)))
    }

    /// A timer fired: a retry is due, or a remote side that was preparing
    /// something should be asked again.
    pub(super) async fn timer_due(&self, id: &AcquisitionId) -> Result<(), CoreError> {
        let Some(acquisition) = self.repo.get(id).await? else {
            return Ok(());
        };
        match acquisition.state {
            AcquisitionState::Waiting => {
                let applied = self
                    .apply(&acquisition, AcquisitionEvent::RetryDue, |a| {
                        if let Some(step) = a.plan.current_mut() {
                            step.status = StepStatus::Pending;
                        }
                    })
                    .await?;
                if matches!(applied, Applied::Saved(_)) {
                    self.wake(id);
                }
            }
            AcquisitionState::Resolving
            | AcquisitionState::Downloading
            | AcquisitionState::Placing => self.wake(id),
            _ => {}
        }
        Ok(())
    }

    // ---- resolving and submitting --------------------------------------------

    /// Resolves the current step's links and hands the job to its client. The
    /// plan of what will be downloaded is stored before the client is called, so
    /// a crash in between is recovered by asking the client what it has.
    async fn resolve_step(&self, acquisition: Acquisition) -> Result<bool, CoreError> {
        if let Err(error) = super::stream_only_guard::ensure_downloadable(&acquisition.locator) {
            return self.step_failed(acquisition, error).await;
        }
        if let Some(until) = waiting_until(&acquisition) {
            if until > self.now() {
                self.schedule(&acquisition.id, until);
                return Ok(false);
            }
        }
        let Some(step) = acquisition.plan.current().cloned() else {
            let error = CoreError::permanent("The plan of this download has no step.");
            return self.step_failed(acquisition, error).await;
        };
        let prepared = match self.prepare(&acquisition, &step).await {
            Ok(prepared) => prepared,
            Err(error) => return self.step_failed(acquisition, error).await,
        };
        let (client, job, files, title) = match prepared {
            Prepared::Pending(delay) => return self.wait_for_host(acquisition, delay).await,
            Prepared::Job {
                client,
                job,
                files,
                title,
            } => (client, job, files, title),
        };
        let Some(acquisition) = self.record_plan(acquisition, files, title).await? else {
            return Ok(false);
        };
        let resuming = step.remote_id.is_some();
        let reference = match self.submit(&client, &job, resuming).await {
            Ok(reference) => reference,
            Err(error) => return self.step_failed(acquisition, error).await,
        };
        self.job_started(acquisition, client, reference, resuming)
            .await?;
        Ok(false)
    }

    async fn prepare(
        &self,
        acquisition: &Acquisition,
        step: &PlanStep,
    ) -> Result<Prepared, CoreError> {
        match &step.executor {
            Executor::Engine {
                client,
                transport: Transport::NativeTorrent,
                ..
            } => {
                // ADR-0018: the engine takes the torrent itself; no link
                // resolver is involved, so the plan's resolver id is unused.
                let client = self.providers.client(client).ok_or_else(|| {
                    CoreError::unavailable(
                        "The download client for this torrent is no longer available.",
                    )
                })?;
                let job = ClientJob {
                    acquisition: acquisition.id.clone(),
                    payload: JobPayload::Torrent(acquisition.locator.clone()),
                    folder: job_folder(&acquisition.id),
                    label: self.config.label.clone(),
                    resolver: None,
                    target: acquisition.target,
                    selected_files: acquisition.plan.selected_files().to_vec(),
                };
                Ok(Prepared::Job {
                    client,
                    job: Box::new(job),
                    files: Vec::new(),
                    title: None,
                })
            }
            Executor::Engine {
                client,
                resolver,
                transport: Transport::Http,
            } => {
                let resolver = self.providers.resolver(resolver).ok_or_else(|| {
                    CoreError::unavailable(
                        "The account that resolves this link is no longer available.",
                    )
                })?;
                let client = self.providers.client(client).ok_or_else(|| {
                    CoreError::unavailable(
                        "The download client for this link is no longer available.",
                    )
                })?;
                let links = {
                    let _permit = self
                        .resolve_semaphore
                        .acquire()
                        .await
                        .map_err(|_| CoreError::unavailable("resolve gate closed"))?;
                    match resolver
                        .resolve_with_context(
                            &acquisition.locator,
                            acquisition.media.as_ref(),
                            acquisition.target.as_ref(),
                            Some(acquisition.title.as_str()),
                            acquisition.plan.selected_files(),
                        )
                        .await?
                    {
                        ResolveOutcome::Pending { retry_after } => {
                            return Ok(Prepared::Pending(retry_after));
                        }
                        ResolveOutcome::Ready(links) => links,
                    }
                };
                if links.is_empty() {
                    return Err(CoreError::not_found(
                        "The host returned no files for this link.",
                    ));
                }
                let files = links.iter().map(file_of).collect();
                let title = title_for_links(&links);
                let job = ClientJob {
                    acquisition: acquisition.id.clone(),
                    payload: JobPayload::Links(links),
                    folder: job_folder(&acquisition.id),
                    label: self.config.label.clone(),
                    resolver: Some(resolver.id()),
                    target: acquisition.target,
                    selected_files: acquisition.plan.selected_files().to_vec(),
                };
                Ok(Prepared::Job {
                    client,
                    job: Box::new(job),
                    files,
                    title,
                })
            }
            Executor::External { client } => {
                let client = self.providers.client(client).ok_or_else(|| {
                    CoreError::unavailable(
                        "The download client for this torrent is no longer available.",
                    )
                })?;
                let job = ClientJob {
                    acquisition: acquisition.id.clone(),
                    payload: JobPayload::Torrent(acquisition.locator.clone()),
                    folder: job_folder(&acquisition.id),
                    label: self.config.label.clone(),
                    resolver: None,
                    target: acquisition.target,
                    selected_files: acquisition.plan.selected_files().to_vec(),
                };
                Ok(Prepared::Job {
                    client,
                    job: Box::new(job),
                    files: Vec::new(),
                    title: None,
                })
            }
        }
    }

    /// Writes down what is about to be downloaded, before the client is asked.
    /// Returns `None` when someone changed the acquisition meanwhile.
    async fn record_plan(
        &self,
        acquisition: Acquisition,
        mut files: Vec<AcquisitionFile>,
        title: Option<String>,
    ) -> Result<Option<Acquisition>, CoreError> {
        let derived = acquisition.title == default_title(&acquisition.locator);
        let applied = self
            .save_same_state(&acquisition, |a| {
                if !files.is_empty() {
                    for file in &mut files {
                        if let Some(existing) = a.files.iter().find(|old| old.name == file.name) {
                            file.tracking = existing.tracking.clone();
                            file.placed_path = existing.placed_path.clone();
                        }
                    }
                    a.files = files;
                }
                if let (true, Some(title)) = (derived, title) {
                    a.title = title;
                }
                if let Some(step) = a.plan.current_mut() {
                    step.status = StepStatus::Running;
                }
            })
            .await?;
        Ok(match applied {
            Applied::Saved(saved) => Some(*saved),
            Applied::Lost { .. } => None,
        })
    }

    async fn submit(
        &self,
        client: &Arc<dyn DownloadClient>,
        job: &ClientJob,
        resuming: bool,
    ) -> Result<ClientRef, CoreError> {
        let reference = client.submit(job).await?;
        if resuming {
            // The job may be paused from before; a running one ignores this.
            match client.control(&reference, ClientCommand::Resume).await {
                Ok(()) => {}
                Err(error) if error.class() == &ErrorClass::NotFound => {}
                Err(error) => {
                    tracing::warn!(acquisition = %job.acquisition, %error, "could not resume a download job");
                }
            }
        }
        Ok(reference)
    }

    /// The client has the job: write that down.
    async fn job_started(
        &self,
        acquisition: Acquisition,
        client: Arc<dyn DownloadClient>,
        reference: ClientRef,
        resuming: bool,
    ) -> Result<(), CoreError> {
        let remote_id = reference.remote_id.clone();
        let applied = match self
            .apply(&acquisition, AcquisitionEvent::Resolved, |a| {
                if let Some(step) = a.plan.current_mut() {
                    step.status = StepStatus::Running;
                    step.remote_id = Some(remote_id);
                }
            })
            .await
        {
            Ok(applied) => applied,
            Err(error) if error.class() == &ErrorClass::NotFound => {
                tracing::debug!(
                    acquisition = %acquisition.id,
                    client = %reference.client,
                    remote_id = %reference.remote_id,
                    "acquisition was removed while submitting; removing orphan job"
                );
                self.control(&reference, ClientCommand::Remove { delete_files: true })
                    .await;
                return Ok(());
            }
            Err(error) => return Err(error),
        };
        match applied {
            Applied::Saved(_) if resuming => {
                // A job that was paused may have finished while we were not
                // looking; its event is long gone, so ask.
                self.catch_up(&client, &reference).await;
            }
            Applied::Saved(_) => {}
            Applied::Lost { actual } => {
                self.reconcile_orphan(&acquisition.id, &reference, actual)
                    .await;
            }
        }
        Ok(())
    }

    /// Looks at what the client says about one job, as if its event had just arrived.
    async fn catch_up(&self, client: &Arc<dyn DownloadClient>, reference: &ClientRef) {
        let items = match client.snapshot().await {
            Ok(items) => items,
            Err(error) => {
                tracing::debug!(%error, "could not look at the download client");
                return;
            }
        };
        if let Some(item) = items.into_iter().find(|item| &item.reference == reference) {
            if let Err(error) = self.on_client_item(item).await {
                tracing::warn!(%error, "could not apply what the download client reports");
            }
        }
    }

    /// The host is still preparing the download: stay in `Resolving`, ask again later.
    async fn wait_for_host(
        &self,
        acquisition: Acquisition,
        delay: Duration,
    ) -> Result<bool, CoreError> {
        let attempts = acquisition.plan.current().map_or(0, |step| step.attempts);
        let until = self.after(delay + self.jitter_for(&acquisition.id, attempts));
        let applied = self
            .save_same_state(&acquisition, |a| {
                if let Some(step) = a.plan.current_mut() {
                    step.status = StepStatus::Waiting {
                        until,
                        reason: "The host is still preparing this download.".to_owned(),
                    };
                }
            })
            .await?;
        if matches!(applied, Applied::Saved(_)) {
            self.schedule(&acquisition.id, until);
        }
        Ok(false)
    }

    // ---- placing ------------------------------------------------------------

    async fn place_step(&self, acquisition: Acquisition) -> Result<bool, CoreError> {
        let Some(folder) = acquisition
            .plan
            .current()
            .and_then(|step| step.content_path.clone())
        else {
            let error = CoreError::permanent("The folder with the finished download is not known.");
            return self.placement_failed(acquisition, error).await;
        };
        match self
            .placement
            .place(&acquisition, &Downloaded { folder })
            .await
        {
            Ok(outcome) => self.placement_done(acquisition, outcome).await,
            Err(error) => self.placement_failed(acquisition, error).await,
        }
    }

    async fn placement_done(
        &self,
        acquisition: Acquisition,
        outcome: PlacementOutcome,
    ) -> Result<bool, CoreError> {
        let import_needed = outcome.import_needed
            && self
                .import
                .as_ref()
                .is_some_and(|service| service.supports(acquisition.media.as_ref()));
        let event = if import_needed {
            AcquisitionEvent::Placed
        } else {
            AcquisitionEvent::PlacedWithoutImport
        };
        let applied = self
            .apply(&acquisition, event, |a| {
                a.files = outcome.files;
                a.error = None;
                a.plan.post_mut().placement = StepStatus::Done;
                if !import_needed {
                    a.plan.post_mut().import = StepStatus::Done;
                }
            })
            .await?;
        if let Applied::Saved(done) = applied {
            if done.state == AcquisitionState::Completed {
                self.after_completed(&done).await;
            } else if done.state == AcquisitionState::Importing {
                self.start_import(done.id.clone());
            }
        }
        Ok(false)
    }

    async fn placement_failed(
        &self,
        acquisition: Acquisition,
        error: CoreError,
    ) -> Result<bool, CoreError> {
        tracing::warn!(acquisition = %acquisition.id, %error, "placement failed");
        let reason = error.message().to_owned();
        self.apply(&acquisition, AcquisitionEvent::Fail, |a| {
            a.plan.post_mut().placement = StepStatus::Failed { reason };
            a.error = Some(error);
        })
        .await?;
        Ok(false)
    }
}

/// When the current step is due to be asked again, if it is waiting.
fn waiting_until(acquisition: &Acquisition) -> Option<Timestamp> {
    match acquisition.plan.current()?.status {
        StepStatus::Waiting { until, .. } => Some(until),
        _ => None,
    }
}

fn file_of(link: &DirectLink) -> AcquisitionFile {
    AcquisitionFile {
        name: link.file_name.clone(),
        size_bytes: link.size_bytes,
        placed_path: None,
        tracking: None,
    }
}
