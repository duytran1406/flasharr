//! Acquisition state to SABnzbd status mapping (emulation.md E60, E65).
//!
//! One explicit `match` over every acquisition state, so a new state fails to
//! compile instead of being silently dropped from the queue or the history.

use flasharr_core::domain::acquisition::AcquisitionState;

/// Where a SABnzbd client sees an acquisition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Placement {
    Queue,
    History,
}

/// A SABnzbd status string.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SabStatus {
    Queued,
    Downloading,
    Extracting,
    Paused,
    Completed,
    Failed,
}

impl SabStatus {
    /// The string SABnzbd clients read.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Queued => "Queued",
            Self::Downloading => "Downloading",
            Self::Extracting => "Extracting",
            Self::Paused => "Paused",
            Self::Completed => "Completed",
            Self::Failed => "Failed",
        }
    }
}

/// The placement and SABnzbd status of every acquisition state.
///
/// Paused is in the queue with status `Paused` (E59 fix: a paused acquisition
/// disappears from neither list). Importing is in the history as `Completed` (E64).
pub fn placement_of(state: AcquisitionState) -> (Placement, SabStatus) {
    match state {
        AcquisitionState::Queued => (Placement::Queue, SabStatus::Queued),
        AcquisitionState::Resolving => (Placement::Queue, SabStatus::Downloading),
        AcquisitionState::Downloading => (Placement::Queue, SabStatus::Downloading),
        AcquisitionState::Placing => (Placement::Queue, SabStatus::Extracting),
        AcquisitionState::Importing => (Placement::History, SabStatus::Completed),
        AcquisitionState::Completed => (Placement::History, SabStatus::Completed),
        AcquisitionState::Paused => (Placement::Queue, SabStatus::Paused),
        AcquisitionState::Waiting => (Placement::Queue, SabStatus::Queued),
        AcquisitionState::Failed => (Placement::History, SabStatus::Failed),
        AcquisitionState::Cancelled => (Placement::History, SabStatus::Failed),
    }
}
