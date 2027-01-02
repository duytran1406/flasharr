//! Requesting an import from Sonarr or Radarr and driving it to a terminal state.
//!
//! [`ImportService::run`] is what the pipeline calls once placement reports
//! `import_needed`. It moves the acquisition to `Importing`, asks the library
//! manager once for a ticket, then polls through [`super::confirm`] until the
//! import is confirmed, rejected or out of time.
//!
//! # Where the ticket lives
//!
//! Task M5-2 says the ticket, the attempt count and the deadline are stored on
//! the plan step, so a restart resumes instead of asking twice. The frozen
//! domain has no field for a ticket on `PostSteps`, and this lane may not edit
//! `domain/plan.rs`. The three values are therefore encoded in the import post
//! step's `StepStatus::Waiting::reason` by [`encode_state`], with a `v1:` prefix
//! so a future field can be added without guessing at old rows.
//!
//! ponytail: reason carries machine state as well as text. Ceiling: anything
//! reading the reason for display shows the raw string. Upgrade path: give
//! `PostSteps` an `import_ticket: Option<String>` and `import_started_at`
//! when a migration can be taken.
//!
//! # Timeout outcome (spec rule 49)
//!
//! The spec records that the legacy engine path completed after a timeout while
//! the torrent path stayed `Importing`. This service resolves the contradiction
//! one way for both: a timeout ends in `Failed`, with a message that names the
//! timeout and the ticket. `Completed` therefore always means "the library
//! manager confirmed it", which duplicate detection and the UI can rely on. The
//! acquisition can be retried with [`AcquisitionEvent::RetryImport`].

use std::sync::Arc;

use crate::{
    app::events::EventBus,
    domain::{
        acquisition::{
            transition, Acquisition, AcquisitionEvent, AcquisitionFileState, AcquisitionState,
        },
        event::{DomainEvent, Topic},
        ids::AcquisitionId,
        plan::StepStatus,
        time::Timestamp,
        CoreError,
    },
    ports::{
        AcquisitionRepo, Clock, ImportTicket, LibraryKind, LibraryManager, PlacedFiles, SaveOutcome,
    },
};

use super::confirm::{wait_until, Decision, HookRx, ImportConfirmer, DEADLINE_MS};

/// The ports an [`ImportService`] works with.
///
/// `libraries` holds every configured manager (Sonarr and Radarr at once); the
/// one whose kind matches the acquisition's media is used, so a movie is never
/// sent to Sonarr and a series never to Radarr.
pub struct ImportParts {
    pub repo: Arc<dyn AcquisitionRepo>,
    pub libraries: Vec<Arc<dyn LibraryManager>>,
    pub clock: Arc<dyn Clock>,
    pub bus: Arc<EventBus>,
}

/// Drives the `Importing` phase of one acquisition.
pub struct ImportService {
    repo: Arc<dyn AcquisitionRepo>,
    libraries: Vec<Arc<dyn LibraryManager>>,
    clock: Arc<dyn Clock>,
    bus: Arc<EventBus>,
}

impl ImportService {
    pub fn new(parts: ImportParts) -> Self {
        Self {
            repo: parts.repo,
            libraries: parts.libraries,
            clock: parts.clock,
            bus: parts.bus,
        }
    }

    /// Whether a configured manager can import this acquisition. Placement uses
    /// it before claiming an import is possible, so an acquisition whose kind
    /// has no manager completes like one with no managers at all.
    pub fn supports(&self, media: Option<&crate::domain::media::MediaRef>) -> bool {
        self.manager_for(media).is_ok()
    }

    /// The manager that owns this acquisition's media.
    fn manager_for(
        &self,
        media: Option<&crate::domain::media::MediaRef>,
    ) -> Result<&dyn LibraryManager, CoreError> {
        let Some(media) = media else {
            // Nothing to import: the caller should not have started an import.
            return Err(CoreError::invalid(
                "No matching library manager is configured for this import.",
            ));
        };
        let expected = match media.kind {
            crate::domain::media::MediaKind::Movie => LibraryKind::Radarr,
            crate::domain::media::MediaKind::Series => LibraryKind::Sonarr,
        };
        self.libraries
            .iter()
            .map(|manager| manager.as_ref())
            .find(|manager| manager.kind() == expected)
            .ok_or_else(|| {
                CoreError::invalid("No matching library manager is configured for this import.")
            })
    }

    pub async fn request_file(
        &self,
        acquisition: &Acquisition,
        path: String,
    ) -> Result<ImportTicket, CoreError> {
        let manager = self.manager_for(acquisition.media.as_ref())?;
        manager
            .request_import(&PlacedFiles {
                acquisition: acquisition.id.clone(),
                media: acquisition
                    .media
                    .clone()
                    .ok_or_else(|| CoreError::invalid("Missing media"))?,
                target: acquisition
                    .target
                    .ok_or_else(|| CoreError::invalid("Missing target"))?,
                paths: vec![path],
            })
            .await
    }

    pub async fn poll_file(
        &self,
        acquisition: &Acquisition,
        ticket: String,
    ) -> Result<crate::ports::ImportStatus, CoreError> {
        self.manager_for(acquisition.media.as_ref())?
            .import_status(&ImportTicket(ticket))
            .await
    }

    /// Drives one acquisition from placement to a terminal import state.
    ///
    /// `hook` makes a poll run immediately when the library manager signals that
    /// it finished an import; pass `None` for timer-only polling. The hook never
    /// changes state by itself: it only shortens the wait before the next poll.
    ///
    /// Safe to call again after a crash: an acquisition already `Importing` keeps
    /// its stored ticket, attempts and start time, and no second
    /// `request_import` is made.
    pub async fn run(
        &self,
        id: &AcquisitionId,
        mut hook: Option<HookRx>,
    ) -> Result<AcquisitionState, CoreError> {
        let acquired = self.enter_importing(id).await?;
        let (ticket, attempts, started_at) = acquired;
        let library = self.manager_for(self.load(id).await?.media.as_ref())?;
        let confirmer = ImportConfirmer::new(library, self.clock.as_ref(), started_at);
        let mut attempts = attempts;
        loop {
            let current = self.load(id).await?;
            if current.state != AcquisitionState::Importing {
                return Ok(current.state);
            }
            let (decision, next_attempts) = confirmer.poll_once(&ticket, attempts).await;
            attempts = next_attempts;
            self.store_progress(id, &ticket, attempts, started_at).await;
            match decision {
                Decision::Confirmed => return self.settle(id, true, None).await,
                Decision::Rejected { message } => {
                    return self.settle(id, false, Some(message)).await
                }
                Decision::TimedOut => {
                    return self.time_out(id, &ticket, attempts, started_at).await
                }
                Decision::Continue { next_poll_at } => {
                    wait_until(next_poll_at, self.clock.as_ref(), hook.as_mut()).await;
                }
            }
        }
    }

    /// Moves the acquisition to `Importing` if needed and returns its ticket,
    /// attempt count and start time. On a restart the stored ticket is reused.
    async fn enter_importing(
        &self,
        id: &AcquisitionId,
    ) -> Result<(ImportTicket, u32, Timestamp), CoreError> {
        let acq = self.load(id).await?;
        let library = self.manager_for(acq.media.as_ref())?;
        let (acq, started_at) = match acq.state {
            AcquisitionState::Importing => {
                // Restart: the stored start time is the real one.
                let started = decode_state(&acq.plan.post().import)
                    .map(|state| state.started_at)
                    .unwrap_or_else(|| self.clock.now());
                (acq, started)
            }
            AcquisitionState::Placing => {
                let now = self.clock.now();
                let to = transition(acq.state, AcquisitionEvent::Placed)?;
                let mut next = acq.clone();
                next.state = to;
                next.updated_at = now;
                next.plan.post_mut().import = StepStatus::Waiting {
                    until: now,
                    reason: encode_state(&ImportTicket(String::new()), 0, now),
                };
                match self.repo.save_if_state(&next, acq.state).await? {
                    SaveOutcome::Saved => {
                        self.publish(&next);
                        (next, now)
                    }
                    // Someone moved it first: reload and take their version.
                    SaveOutcome::StateChanged { .. } => (self.load(id).await?, now),
                }
            }
            other => {
                return Err(CoreError::invalid(format!(
                    "an import cannot start in state {other:?}"
                )))
            }
        };
        // A ticket already stored means a previous run asked; do not ask again.
        if let Some(state) = decode_state(&acq.plan.post().import) {
            if !state.ticket.0.is_empty() {
                tracing::debug!(
                    acquisition = %id,
                    ticket = %state.ticket.0,
                    attempts = state.attempts,
                    "resuming an import with its stored ticket"
                );
                return Ok((state.ticket, state.attempts, state.started_at));
            }
        }
        let placed = placed_files(&acq)?;
        let ticket = match library.request_import(&placed).await {
            Ok(ticket) => ticket,
            Err(error) => {
                // Placement already finished. Preserve its files and expose an
                // import-only failure instead of leaving a ticketless import.
                self.settle(id, false, Some(error.message().to_owned()))
                    .await?;
                return Err(error);
            }
        };
        self.store_ticket(&acq, &ticket, started_at).await?;
        Ok((ticket, 0, started_at))
    }

    /// Writes the new ticket down before the first poll, so a crash in the first
    /// 8 seconds does not ask again.
    async fn store_ticket(
        &self,
        acq: &Acquisition,
        ticket: &ImportTicket,
        started_at: Timestamp,
    ) -> Result<(), CoreError> {
        let mut next = acq.clone();
        next.updated_at = self.clock.now();
        next.plan.post_mut().import = StepStatus::Waiting {
            until: next.updated_at,
            reason: encode_state(ticket, 0, started_at),
        };
        match self
            .repo
            .save_if_state(&next, AcquisitionState::Importing)
            .await?
        {
            SaveOutcome::Saved => Ok(()),
            SaveOutcome::StateChanged { .. } => Err(CoreError::invalid(
                "Import state changed before its ticket was saved.",
            )),
        }
    }

    /// Records the attempt count after each poll, without changing the state.
    async fn store_progress(
        &self,
        id: &AcquisitionId,
        ticket: &ImportTicket,
        attempts: u32,
        started_at: Timestamp,
    ) {
        let Ok(Some(acq)) = self.repo.get(id).await else {
            return;
        };
        if acq.state != AcquisitionState::Importing {
            return;
        }
        let mut next = acq.clone();
        next.updated_at = self.clock.now();
        next.plan.post_mut().import = StepStatus::Waiting {
            until: next.updated_at,
            reason: encode_state(ticket, attempts, started_at),
        };
        if let Err(error) = self
            .repo
            .save_if_state(&next, AcquisitionState::Importing)
            .await
        {
            tracing::warn!(acquisition = %id, %error, "could not store the import attempt");
        }
    }

    /// Stores the outcome: `Completed` when confirmed, `Failed` with the reason
    /// when rejected. Returns the new state.
    pub(super) async fn settle(
        &self,
        id: &AcquisitionId,
        imported: bool,
        rejection: Option<String>,
    ) -> Result<AcquisitionState, CoreError> {
        let acq = self.load(id).await?;
        if acq.state != AcquisitionState::Importing {
            return Ok(acq.state);
        }
        let event = if imported {
            AcquisitionEvent::Imported
        } else {
            AcquisitionEvent::Fail
        };
        let to = transition(acq.state, event)?;
        let mut next = acq.clone();
        next.state = to;
        next.updated_at = self.clock.now();
        next.plan.post_mut().import = match &rejection {
            Some(message) => StepStatus::Failed {
                reason: message.clone(),
            },
            None => StepStatus::Done,
        };
        // Batch imports confirm only the paths submitted to the manager.
        if imported {
            for file in &mut next.files {
                if let Some(t) = &mut file.tracking {
                    if t.selected && t.ready && t.state == AcquisitionFileState::Downloaded {
                        t.state = if file.placed_path.is_some() {
                            AcquisitionFileState::Imported
                        } else {
                            AcquisitionFileState::Skipped
                        };
                    }
                }
            }
        }
        next.error = rejection.map(CoreError::permanent);
        match self.repo.save_if_state(&next, acq.state).await? {
            SaveOutcome::Saved => {
                if let Some(error) = &next.error {
                    tracing::error!(acquisition = %id, %error, "library import failed");
                }
                self.publish(&next);
                Ok(to)
            }
            // Cancelled or paused while the last poll was in flight: that wins.
            SaveOutcome::StateChanged { actual } => Ok(actual),
        }
    }

    async fn time_out(
        &self,
        id: &AcquisitionId,
        ticket: &ImportTicket,
        attempts: u32,
        started_at: Timestamp,
    ) -> Result<AcquisitionState, CoreError> {
        tracing::warn!(
            acquisition = %id,
            ticket = %ticket.0,
            attempts,
            started_at = started_at.millis(),
            "the import was not confirmed within the deadline"
        );
        let message = format!(
            "Sonarr or Radarr did not confirm the import within {} seconds (ticket {}).",
            DEADLINE_MS / 1000,
            ticket.0
        );
        self.settle(id, false, Some(message)).await
    }

    async fn load(&self, id: &AcquisitionId) -> Result<Acquisition, CoreError> {
        self.repo
            .get(id)
            .await?
            .ok_or_else(|| CoreError::not_found("There is no such download."))
    }

    fn publish(&self, acq: &Acquisition) {
        self.bus.publish(
            Topic::Acquisition,
            DomainEvent::AcquisitionChanged {
                id: acq.id.clone(),
                state: acq.state,
                progress: acq.progress,
                step_index: acq.plan.current_index(),
                step_total: acq.plan.steps().len(),
                files: acq.files.clone(),
                fallback_reason: acq.plan.fallback_reason().map(str::to_owned),
            },
        );
    }
}

/// The import's stored state, as encoded in the post step's reason.
#[derive(Debug, Clone, PartialEq, Eq)]
struct StoredState {
    ticket: ImportTicket,
    attempts: u32,
    started_at: Timestamp,
}

/// `v1:<ticket>:<attempts>:<started_at_ms>`.
///
/// The ticket is a string with no `:` from any of the managers, and `rsplitn`
/// reads from the right, so a ticket that did contain one would still parse.
fn encode_state(ticket: &ImportTicket, attempts: u32, started_at: Timestamp) -> String {
    format!("v1:{}:{}:{}", ticket.0, attempts, started_at.millis())
}

/// Reads what [`encode_state`] wrote; `None` for anything else, including the
/// human-readable failure reasons the same field holds after a rejection.
fn decode_state(status: &StepStatus) -> Option<StoredState> {
    let StepStatus::Waiting { reason, .. } = status else {
        return None;
    };
    let rest = reason.strip_prefix("v1:")?;
    let mut parts = rest.rsplitn(3, ':');
    let started_at = parts.next()?.parse::<i64>().ok()?;
    let attempts = parts.next()?.parse::<u32>().ok()?;
    let ticket = parts.next()?;
    Some(StoredState {
        ticket: ImportTicket(ticket.to_owned()),
        attempts,
        started_at: Timestamp(started_at),
    })
}

/// The files the library manager should import.
fn placed_files(acq: &Acquisition) -> Result<PlacedFiles, CoreError> {
    let media = acq
        .media
        .clone()
        .ok_or_else(|| CoreError::permanent("This download has no media information to import."))?;
    let target = acq
        .target
        .ok_or_else(|| CoreError::permanent("This download has no episode or movie to import."))?;
    let paths: Vec<String> = acq
        .files
        .iter()
        .filter_map(|file| file.placed_path.clone())
        .collect();
    if paths.is_empty() {
        return Err(CoreError::permanent(
            "No file of this download has been placed, so there is nothing to import.",
        ));
    }
    Ok(PlacedFiles {
        acquisition: acq.id.clone(),
        media,
        target,
        paths,
    })
}
