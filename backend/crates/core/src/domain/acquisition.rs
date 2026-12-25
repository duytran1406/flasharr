//! Acquisitions and their state machine (ARCHITECTURE section 3).
//!
//! Every state change goes through [`transition`]. The legacy code had a state
//! machine that nothing called and assigned states directly
//! (`specs/acquisition.md` rule 2); here the store only accepts a state that
//! came out of this function.

use serde::{Deserialize, Serialize};

use super::{
    error::CoreError,
    event::Progress,
    ids::AcquisitionId,
    locator::Locator,
    media::{MediaRef, Target},
    plan::Plan,
    time::Timestamp,
};

/// Where an acquisition stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AcquisitionState {
    Queued,
    /// Getting direct links, adding to a client, or waiting for a remote item to be ready.
    Resolving,
    Downloading,
    /// Moving, linking or copying the finished files into place.
    Placing,
    /// Waiting for Sonarr or Radarr to import the placed files.
    Importing,
    Completed,
    Paused,
    /// A retry is due at a later time.
    Waiting,
    Failed,
    Cancelled,
}

impl AcquisitionState {
    /// Every state, for tests and for listing filters.
    pub const ALL: [Self; 10] = [
        Self::Queued,
        Self::Resolving,
        Self::Downloading,
        Self::Placing,
        Self::Importing,
        Self::Completed,
        Self::Paused,
        Self::Waiting,
        Self::Failed,
        Self::Cancelled,
    ];

    /// True for states nothing will move out of without a user action.
    pub fn is_finished(self) -> bool {
        matches!(self, Self::Completed | Self::Failed | Self::Cancelled)
    }
}

/// What happened to an acquisition.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AcquisitionEvent {
    /// A worker took the acquisition.
    Start,
    /// Links are resolved or the client accepted the job; bytes are moving.
    Resolved,
    /// All bytes are on disk.
    Downloaded,
    /// Files are in place and a library manager must import them.
    Placed,
    /// Files are in place and nobody needs to import them.
    PlacedWithoutImport,
    /// The library manager confirmed the import.
    Imported,
    /// The current step cannot work; the next plan step starts.
    NextStep,
    /// A retryable failure; try again later.
    RetryLater,
    /// The retry time has come.
    RetryDue,
    Pause,
    Resume,
    Fail,
    Cancel,
    /// The user asks to start again from the beginning.
    Retry,
    /// The user asks to place the downloaded files again.
    RetryPlacement,
    /// The user asks to request the import again.
    RetryImport,
}

impl AcquisitionEvent {
    /// Every event, for tests.
    pub const ALL: [Self; 16] = [
        Self::Start,
        Self::Resolved,
        Self::Downloaded,
        Self::Placed,
        Self::PlacedWithoutImport,
        Self::Imported,
        Self::NextStep,
        Self::RetryLater,
        Self::RetryDue,
        Self::Pause,
        Self::Resume,
        Self::Fail,
        Self::Cancel,
        Self::Retry,
        Self::RetryPlacement,
        Self::RetryImport,
    ];
}

/// An event that is not allowed in the current state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("event {event:?} is not allowed in state {from:?}")]
pub struct InvalidTransition {
    pub from: AcquisitionState,
    pub event: AcquisitionEvent,
}

impl From<InvalidTransition> for CoreError {
    fn from(error: InvalidTransition) -> Self {
        CoreError::invalid(error.to_string())
    }
}

/// The next state, or an error if the event is not allowed in this state.
pub fn transition(
    from: AcquisitionState,
    event: AcquisitionEvent,
) -> Result<AcquisitionState, InvalidTransition> {
    use AcquisitionEvent as E;
    use AcquisitionState as S;

    let to = match (from, event) {
        (S::Queued, E::Start) => S::Resolving,
        (S::Resolving, E::Resolved) => S::Downloading,
        (S::Downloading, E::Downloaded) => S::Placing,
        (S::Placing, E::Placed) => S::Importing,
        (S::Placing, E::PlacedWithoutImport) | (S::Importing, E::Imported) => S::Completed,
        (S::Resolving | S::Downloading, E::NextStep) => S::Resolving,
        (S::Resolving | S::Downloading, E::RetryLater) => S::Waiting,
        (S::Waiting, E::RetryDue) | (S::Paused, E::Resume) => S::Queued,
        (S::Queued | S::Resolving | S::Downloading | S::Waiting, E::Pause) => S::Paused,
        (
            S::Queued | S::Resolving | S::Downloading | S::Placing | S::Importing | S::Waiting,
            E::Fail,
        ) => S::Failed,
        (
            S::Queued
            | S::Resolving
            | S::Downloading
            | S::Placing
            | S::Importing
            | S::Paused
            | S::Waiting,
            E::Cancel,
        ) => S::Cancelled,
        (S::Failed | S::Cancelled, E::Retry) => S::Queued,
        (S::Failed, E::RetryPlacement) => S::Placing,
        (S::Failed, E::RetryImport) => S::Importing,
        _ => return Err(InvalidTransition { from, event }),
    };
    Ok(to)
}

/// Who asked for an acquisition.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    /// A user in the Flasharr interface.
    Ui,
    /// Sonarr, through the download-client emulation.
    Sonarr,
    /// Radarr, through the download-client emulation.
    Radarr,
}

/// One file of an acquisition.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AcquisitionFile {
    /// Path relative to the acquisition's download folder.
    pub name: String,
    pub size_bytes: Option<u64>,
    /// Where placement put it, once placed.
    pub placed_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tracking: Option<AcquisitionFileTracking>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AcquisitionFileState {
    Pending,
    Downloading,
    Downloaded,
    Importing,
    Imported,
    Skipped,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AcquisitionFileTracking {
    pub index: Option<usize>,
    pub done_bytes: u64,
    pub selected: bool,
    pub ready: bool,
    pub state: AcquisitionFileState,
    pub error: Option<String>,
    pub ticket: Option<String>,
    #[serde(default)]
    pub import_started_at: Option<i64>,
}

/// One thing Flasharr is fetching or has fetched, whichever executor does it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Acquisition {
    pub id: AcquisitionId,
    pub origin: Origin,
    /// What the user sees in lists: the release name or the file name.
    pub title: String,
    pub media: Option<MediaRef>,
    pub target: Option<Target>,
    pub locator: Locator,
    pub state: AcquisitionState,
    /// The last progress recorded; `None` before any byte moved.
    pub progress: Option<Progress>,
    /// The files of this acquisition, known once its links are resolved. Placement
    /// records where each one was put.
    #[serde(default)]
    pub files: Vec<AcquisitionFile>,
    pub plan: Plan,
    /// The last failure, shown with its class.
    pub error: Option<CoreError>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    /// Groups acquisitions created by one bulk request; `None` for a single
    /// title grabbed on its own. Client-generated, stored verbatim, never
    /// parsed or used for authorization (ADR 0017).
    #[serde(default)]
    pub batch_id: Option<String>,
    /// Display name of the batch, as the client named it at create time.
    #[serde(default)]
    pub batch_name: Option<String>,
}

/// The most bytes a `batch_id` may carry: a client-generated string, opaque to
/// the server (ADR 0017).
pub const MAX_BATCH_ID_BYTES: usize = 128;

/// Validates a batch identity as given by a request: `batch_id` is opaque and
/// bounded, and a `batch_name` without a `batch_id` names nothing (ADR 0017).
pub fn validate_batch(batch_id: Option<&str>, batch_name: Option<&str>) -> Result<(), CoreError> {
    let Some(batch_id) = batch_id else {
        if batch_name.is_some() {
            return Err(CoreError::invalid("A batch name needs a batch id to name."));
        }
        return Ok(());
    };
    if batch_id.len() > MAX_BATCH_ID_BYTES {
        return Err(CoreError::invalid(format!(
            "The batch_id may have at most {MAX_BATCH_ID_BYTES} bytes."
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{AcquisitionEvent as E, AcquisitionState as S, *};

    /// Every allowed (from, event, to). Everything else must be rejected.
    const ALLOWED: &[(S, E, S)] = &[
        (S::Queued, E::Start, S::Resolving),
        (S::Queued, E::Pause, S::Paused),
        (S::Queued, E::Fail, S::Failed),
        (S::Queued, E::Cancel, S::Cancelled),
        (S::Resolving, E::Resolved, S::Downloading),
        (S::Resolving, E::NextStep, S::Resolving),
        (S::Resolving, E::RetryLater, S::Waiting),
        (S::Resolving, E::Pause, S::Paused),
        (S::Resolving, E::Fail, S::Failed),
        (S::Resolving, E::Cancel, S::Cancelled),
        (S::Downloading, E::Downloaded, S::Placing),
        (S::Downloading, E::NextStep, S::Resolving),
        (S::Downloading, E::RetryLater, S::Waiting),
        (S::Downloading, E::Pause, S::Paused),
        (S::Downloading, E::Fail, S::Failed),
        (S::Downloading, E::Cancel, S::Cancelled),
        (S::Placing, E::Placed, S::Importing),
        (S::Placing, E::PlacedWithoutImport, S::Completed),
        (S::Placing, E::Fail, S::Failed),
        (S::Placing, E::Cancel, S::Cancelled),
        (S::Importing, E::Imported, S::Completed),
        (S::Importing, E::Fail, S::Failed),
        (S::Importing, E::Cancel, S::Cancelled),
        (S::Paused, E::Resume, S::Queued),
        (S::Paused, E::Cancel, S::Cancelled),
        (S::Waiting, E::RetryDue, S::Queued),
        (S::Waiting, E::Pause, S::Paused),
        (S::Waiting, E::Fail, S::Failed),
        (S::Waiting, E::Cancel, S::Cancelled),
        (S::Failed, E::Retry, S::Queued),
        (S::Failed, E::RetryPlacement, S::Placing),
        (S::Failed, E::RetryImport, S::Importing),
        (S::Cancelled, E::Retry, S::Queued),
    ];

    #[test]
    fn every_pair_is_either_listed_or_rejected() {
        for from in S::ALL {
            for event in E::ALL {
                let expected = ALLOWED
                    .iter()
                    .find(|(state, ev, _)| *state == from && *ev == event)
                    .map(|(_, _, to)| *to);
                let actual = transition(from, event).ok();
                assert_eq!(actual, expected, "{from:?} + {event:?}");
            }
        }
    }

    #[test]
    fn the_allowed_table_has_no_duplicates() {
        for (index, (from, event, _)) in ALLOWED.iter().enumerate() {
            let later = ALLOWED.iter().skip(index + 1);
            assert!(
                !later.clone().any(|(f, e, _)| f == from && e == event),
                "{from:?} {event:?}"
            );
        }
    }

    #[test]
    fn completed_is_final_and_failed_or_cancelled_can_be_retried() {
        assert!(E::ALL
            .iter()
            .all(|event| transition(S::Completed, *event).is_err()));
        assert_eq!(transition(S::Failed, E::Retry), Ok(S::Queued));
        assert_eq!(transition(S::Cancelled, E::Retry), Ok(S::Queued));
        assert!(
            S::Completed.is_finished() && S::Failed.is_finished() && S::Cancelled.is_finished()
        );
        assert!(!S::Waiting.is_finished());
    }

    #[test]
    fn the_happy_path_reaches_completed() {
        let path = [E::Start, E::Resolved, E::Downloaded, E::Placed, E::Imported];
        let end = path
            .iter()
            .try_fold(S::Queued, |state, event| transition(state, *event));
        assert_eq!(end, Ok(S::Completed));
    }

    #[test]
    fn a_rejected_event_becomes_an_invalid_core_error() {
        let error: CoreError = transition(S::Completed, E::Start).unwrap_err().into();
        assert_eq!(error.class(), &crate::domain::ErrorClass::Invalid);
        assert!(error.message().contains("Start"));
    }

    #[test]
    fn a_batch_name_without_a_batch_id_is_refused() {
        let error = validate_batch(None, Some("Breaking Bad S01")).unwrap_err();
        assert_eq!(error.class(), &crate::domain::ErrorClass::Invalid);
    }

    #[test]
    fn batch_rules_at_the_boundaries() {
        assert!(validate_batch(None, None).is_ok());
        assert!(validate_batch(Some("b1"), None).is_ok());
        assert!(validate_batch(Some("b1"), Some("Breaking Bad S01")).is_ok());
        let long = "x".repeat(MAX_BATCH_ID_BYTES + 1);
        let error = validate_batch(Some(&long), None).unwrap_err();
        assert_eq!(error.class(), &crate::domain::ErrorClass::Invalid);
        assert!(validate_batch(Some(&"x".repeat(MAX_BATCH_ID_BYTES)), None).is_ok());
    }
}
