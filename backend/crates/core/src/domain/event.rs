//! Events published on the event bus and delivered to browsers by topic
//! (ARCHITECTURE section 8).

use serde::{Deserialize, Serialize};

use super::{
    acquisition::AcquisitionState,
    ids::{AcquisitionId, ClientId, SearchId},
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
}

#[cfg(test)]
mod tests {
    use super::*;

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
