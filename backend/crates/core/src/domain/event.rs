//! Events published on the event bus and delivered to browsers by topic
//! (ARCHITECTURE section 8).

use serde::{Deserialize, Serialize};

use super::{
    acquisition::AcquisitionState,
    ids::{AcquisitionId, CandidateId, ClientId, SearchId, SourceId},
    release::CacheState,
    search::SearchRow,
};

/// A stream of related events that a browser subscribes to.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Topic {
    Acquisition,
    Torrent { client: ClientId },
    Search { search: SearchId },
    Settings,
    Provider,
    System,
}

impl Topic {
    /// The topic as written on the wire, for example `torrent:qbit-main`.
    pub fn key(&self) -> String {
        match self {
            Self::Acquisition => "acquisition".to_owned(),
            Self::Torrent { client } => format!("torrent:{client}"),
            Self::Search { search } => format!("search:{search}"),
            Self::Settings => "settings".to_owned(),
            Self::Provider => "provider".to_owned(),
            Self::System => "system".to_owned(),
        }
    }
}

/// Transfer progress of one acquisition.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Progress {
    pub done_bytes: u64,
    pub total_bytes: Option<u64>,
    /// Current speed, measured over a short recent window, not since the start.
    pub bytes_per_sec: u64,
}

/// Something that happened, addressed to one topic.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DomainEvent {
    AcquisitionChanged {
        id: AcquisitionId,
        state: AcquisitionState,
        progress: Option<Progress>,
        step_index: usize,
        step_total: usize,
        fallback_reason: Option<String>,
    },
    AcquisitionRemoved {
        id: AcquisitionId,
    },
    SettingsChanged {
        section: String,
    },
    ProviderStatusChanged {
        instance: String,
        healthy: bool,
        message: String,
    },
    /// A source of one search has been asked (search events, M3-7).
    SearchSourceStarted {
        search: SearchId,
        source: SourceId,
        label: String,
    },
    /// Rows arrived for one search.
    SearchCandidates {
        search: SearchId,
        source: SourceId,
        /// The rows, in display order.
        rows: Vec<SearchRow>,
        /// Where each new candidate goes in the display order.
        placements: Vec<(usize, CandidateId)>,
    },
    /// A source of one search has answered.
    SearchSourceFinished {
        search: SearchId,
        source: SourceId,
        count: usize,
    },
    /// A source of one search failed or timed out.
    SearchSourceFailed {
        search: SearchId,
        source: SourceId,
        message: String,
    },
    /// The debrid cache answers of one search.
    SearchCacheUpdated {
        search: SearchId,
        /// The candidates whose cache state changed.
        updates: Vec<(CandidateId, CacheState)>,
    },
    /// Every source of one search has answered.
    SearchDone {
        search: SearchId,
        total: usize,
    },
}

impl DomainEvent {
    /// The item this event is about, within its topic. Within one batching tick
    /// only the newest event per item is sent (`ACCEPTANCE.md` B-RT-01).
    pub fn item_key(&self) -> String {
        match self {
            Self::AcquisitionChanged { id, .. } | Self::AcquisitionRemoved { id } => {
                format!("acquisition:{id}")
            }
            Self::SettingsChanged { section } => format!("settings:{section}"),
            Self::ProviderStatusChanged { instance, .. } => format!("provider:{instance}"),
            // Each per-source event is a one-shot step, so each gets its own
            // item key: coalescing them would drop the "searching" state and
            // the browser would never show a source starting (A-M3-1).
            Self::SearchSourceStarted { search, source, .. } => {
                format!("search:{search}:source-started:{source}")
            }
            Self::SearchSourceFinished { search, source, .. } => {
                format!("search:{search}:source-finished:{source}")
            }
            Self::SearchSourceFailed { search, source, .. } => {
                format!("search:{search}:source-failed:{source}")
            }
            Self::SearchCandidates { search, source, .. } => {
                format!("search:{search}:rows:{source}")
            }
            Self::SearchCacheUpdated { search, .. } => format!("search:{search}:cache"),
            Self::SearchDone { search, .. } => format!("search:{search}:done"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changes_and_removal_of_one_acquisition_share_an_item_key() {
        let id = AcquisitionId::new("a1").unwrap();
        let changed = DomainEvent::AcquisitionChanged {
            id: id.clone(),
            state: AcquisitionState::Downloading,
            progress: None,
            step_index: 0,
            step_total: 1,
            fallback_reason: None,
        };
        let removed = DomainEvent::AcquisitionRemoved { id };
        assert_eq!(changed.item_key(), removed.item_key());
        let other = DomainEvent::SettingsChanged {
            section: "a1".into(),
        };
        assert_ne!(changed.item_key(), other.item_key());
    }

    #[test]
    fn topic_keys_are_stable() {
        let client = ClientId::new("qbit-main").unwrap();
        let search = SearchId::new("s1").unwrap();
        assert_eq!(Topic::Acquisition.key(), "acquisition");
        assert_eq!(Topic::Torrent { client }.key(), "torrent:qbit-main");
        assert_eq!(Topic::Search { search }.key(), "search:s1");
        assert_eq!(Topic::Settings.key(), "settings");
        assert_eq!(Topic::Provider.key(), "provider");
        assert_eq!(Topic::System.key(), "system");
    }
}
