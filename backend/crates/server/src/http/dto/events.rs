//! The wire form of domain events, for the WebSocket feed.
//!
//! Core types do not derive `ts_rs::TS` (`adr/0004`), so these mirror them. The
//! mirror serialises to exactly the same JSON as the core type; a test checks it.

use flasharr_core::domain::{
    acquisition::AcquisitionState,
    event::{DomainEvent, Progress},
};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Where an acquisition stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum AcquisitionStateDto {
    Queued,
    Resolving,
    Downloading,
    Placing,
    Importing,
    Completed,
    Paused,
    Waiting,
    Failed,
    Cancelled,
}

impl From<AcquisitionState> for AcquisitionStateDto {
    fn from(state: AcquisitionState) -> Self {
        match state {
            AcquisitionState::Queued => Self::Queued,
            AcquisitionState::Resolving => Self::Resolving,
            AcquisitionState::Downloading => Self::Downloading,
            AcquisitionState::Placing => Self::Placing,
            AcquisitionState::Importing => Self::Importing,
            AcquisitionState::Completed => Self::Completed,
            AcquisitionState::Paused => Self::Paused,
            AcquisitionState::Waiting => Self::Waiting,
            AcquisitionState::Failed => Self::Failed,
            AcquisitionState::Cancelled => Self::Cancelled,
        }
    }
}

/// Transfer progress of one acquisition.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ProgressDto {
    #[ts(type = "number")]
    pub done_bytes: u64,
    #[ts(type = "number | null")]
    pub total_bytes: Option<u64>,
    /// Current speed, over a short recent window.
    #[ts(type = "number")]
    pub bytes_per_sec: u64,
}

impl From<Progress> for ProgressDto {
    fn from(progress: Progress) -> Self {
        Self {
            done_bytes: progress.done_bytes,
            total_bytes: progress.total_bytes,
            bytes_per_sec: progress.bytes_per_sec,
        }
    }
}

/// Something that happened, as sent to the browser.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum EventDto {
    AcquisitionChanged {
        id: String,
        state: AcquisitionStateDto,
        progress: Option<ProgressDto>,
    },
    AcquisitionRemoved {
        id: String,
    },
    SettingsChanged {
        section: String,
    },
    ProviderStatusChanged {
        instance: String,
        healthy: bool,
        message: String,
    },
}

impl From<&DomainEvent> for EventDto {
    fn from(event: &DomainEvent) -> Self {
        match event {
            DomainEvent::AcquisitionChanged {
                id,
                state,
                progress,
            } => Self::AcquisitionChanged {
                id: id.to_string(),
                state: (*state).into(),
                progress: progress.map(Into::into),
            },
            DomainEvent::AcquisitionRemoved { id } => {
                Self::AcquisitionRemoved { id: id.to_string() }
            }
            DomainEvent::SettingsChanged { section } => Self::SettingsChanged {
                section: section.clone(),
            },
            DomainEvent::ProviderStatusChanged {
                instance,
                healthy,
                message,
            } => Self::ProviderStatusChanged {
                instance: instance.clone(),
                healthy: *healthy,
                message: message.clone(),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use flasharr_core::domain::ids::AcquisitionId;

    use super::*;

    fn every_variant() -> Vec<DomainEvent> {
        let id = AcquisitionId::new("a1").unwrap();
        let progress = Progress {
            done_bytes: 10,
            total_bytes: Some(100),
            bytes_per_sec: 5,
        };
        let mut events: Vec<DomainEvent> = AcquisitionState::ALL
            .iter()
            .map(|state| DomainEvent::AcquisitionChanged {
                id: id.clone(),
                state: *state,
                progress: Some(progress),
            })
            .collect();
        events.push(DomainEvent::AcquisitionChanged {
            id: id.clone(),
            state: AcquisitionState::Queued,
            progress: None,
        });
        events.push(DomainEvent::AcquisitionRemoved { id });
        events.push(DomainEvent::SettingsChanged {
            section: "general".into(),
        });
        events.push(DomainEvent::ProviderStatusChanged {
            instance: "qbit-1".into(),
            healthy: false,
            message: "down".into(),
        });
        events
    }

    #[test]
    fn every_domain_event_converts_to_identical_json() {
        for event in every_variant() {
            let core = serde_json::to_value(&event).unwrap();
            let dto = serde_json::to_value(EventDto::from(&event)).unwrap();
            assert_eq!(core, dto, "{event:?}");
        }
    }
}
