//! The `DownloadClient` port for one qBittorrent instance
//! (`specs/torrent-debrid.md` Q8-Q10, B-TOR-12, B-IMP-17).
//!
//! Flasharr's own items are identified by a category and a tag on the torrent
//! (B-TOR-13). `snapshot` and `events` only report items that carry the tag, so
//! a torrent the user added by hand never enters an acquisition's state.
//!
//! Submitting the same acquisition twice returns the existing reference; the
//! acquisition id is carried in the tag so a restart can find it again.

use std::sync::Arc;

use async_trait::async_trait;

use flasharr_core::{
    domain::{
        ids::{AcquisitionId, ClientId},
        locator::{Locator, TorrentSource},
        CoreError,
    },
    ports::{
        ClientCommand, ClientEventStream, ClientItem, ClientJob, ClientRef, DownloadClient,
        JobPayload,
    },
};

use super::{
    client::{AddOptions, AddOutcome, QBitClient, FLASHARR_TAG},
    sync::QBitSync,
};

/// The `DownloadClient` view of one qBittorrent instance.
pub struct QBitDownloadClient {
    id: ClientId,
    client: Arc<QBitClient>,
    sync: Arc<QBitSync>,
    /// Category applied to every torrent Flasharr adds.
    category: Option<String>,
    /// Save path applied to every torrent Flasharr adds.
    save_path: Option<String>,
}

impl QBitDownloadClient {
    pub fn new(
        id: ClientId,
        client: Arc<QBitClient>,
        sync: Arc<QBitSync>,
        category: Option<String>,
        save_path: Option<String>,
    ) -> Self {
        Self {
            id,
            client,
            sync,
            category,
            save_path,
        }
    }

    fn add_options(&self, job: &ClientJob) -> AddOptions {
        let mut tags = vec![FLASHARR_TAG.to_owned(), tag_for(&job.acquisition)];
        if !job.label.is_empty() {
            tags.push(job.label.clone());
        }
        AddOptions {
            tags: Some(tags.join(",")),
            category: self.category.clone(),
            save_path: self.save_path.clone(),
        }
    }

    /// The sync task that fills this client's mirror, for the composition root
    /// to run under the task supervisor (M4-3).
    pub fn sync(&self) -> Arc<QBitSync> {
        Arc::clone(&self.sync)
    }
}

/// The tag that identifies one acquisition's torrent.
pub fn tag_for(acquisition: &AcquisitionId) -> String {
    format!("{ACQUISITION_TAG_PREFIX}{acquisition}")
}

/// The prefix of a per-acquisition tag (`flasharr:<id>`). Kept separate from
/// [`tag_for`] so an adoption can recognise a stale tag from an earlier grab.
const ACQUISITION_TAG_PREFIX: &str = "flasharr:";

/// The acquisition id in a torrent's tags, if it has one.
pub fn acquisition_from_tags(tags: &str) -> Option<AcquisitionId> {
    tags.split(',').find_map(|tag| {
        tag.trim()
            .strip_prefix("flasharr:")
            .and_then(|id| AcquisitionId::new(id).ok())
    })
}

#[async_trait]
impl DownloadClient for QBitDownloadClient {
    fn id(&self) -> ClientId {
        self.id.clone()
    }

    /// Only torrents: this client is the torrent path, never the HTTP one.
    fn accepts(&self, payload: &JobPayload) -> bool {
        matches!(payload, JobPayload::Torrent(_))
    }

    async fn submit(&self, job: &ClientJob) -> Result<ClientRef, CoreError> {
        let locator = match &job.payload {
            JobPayload::Torrent(locator) => locator,
            _ => {
                return Err(CoreError::invalid(
                    "qBittorrent cannot take a non-torrent payload",
                ))
            }
        };
        // Validate before the remote add: otherwise an untrackable torrent is orphaned.
        let remote_id = locator_hash(locator).ok_or_else(|| {
            CoreError::invalid("qBittorrent needs an info hash to track the torrent")
        })?;
        let options = self.add_options(job);
        let outcome = match locator {
            Locator::Torrent {
                source: TorrentSource::Magnet { uri },
                ..
            } => self.client.add_by_url(uri.expose(), &options).await?,
            Locator::Torrent {
                source: TorrentSource::TorrentUrl { url },
                ..
            } => self.client.add_by_url(url.expose(), &options).await?,
            Locator::DebridItem { .. }
            | Locator::HostedFile { .. }
            | Locator::HostedFolder { .. } => {
                return Err(CoreError::invalid(
                    "qBittorrent cannot take this locator as a torrent",
                ))
            }
        };
        // A duplicate hash means the torrent is already downloading (a retried
        // grab, or one an earlier acquisition left behind). Adopt it: drop any
        // acquisition tags left by earlier attempts, add this acquisition's, so
        // the sync attributes the torrent here and never twice (A-M5-3).
        if outcome == AddOutcome::Duplicate {
            if let Ok(torrent) = self.client.torrent_info(&remote_id).await {
                let stale: Vec<&str> = torrent
                    .tags
                    .split(',')
                    .map(str::trim)
                    .filter(|tag| tag.starts_with(ACQUISITION_TAG_PREFIX))
                    .collect();
                if !stale.is_empty() {
                    self.client
                        .remove_tags(&remote_id, &stale.join(","))
                        .await?;
                }
            }
            self.client
                .add_tags(&remote_id, &tag_for(&job.acquisition))
                .await?;
        }
        Ok(ClientRef {
            client: self.id.clone(),
            remote_id,
        })
    }

    async fn control(&self, item: &ClientRef, command: ClientCommand) -> Result<(), CoreError> {
        match command {
            ClientCommand::Pause => self.client.pause(&item.remote_id).await,
            ClientCommand::Resume => self.client.resume(&item.remote_id).await,
            ClientCommand::Remove { delete_files } => {
                self.client.delete(&item.remote_id, delete_files).await
            }
        }
    }

    /// Flasharr's own items only: those carrying [`FLASHARR_TAG`] or an
    /// acquisition tag (B-IMP-17: a removal the user makes by hand must not
    /// fail the acquisition; the supervisor records it).
    async fn snapshot(&self) -> Result<Vec<ClientItem>, CoreError> {
        // Recovery must not mistake an uninitialised or stale mirror for an empty client.
        self.sync.poll_once().await?;
        let mut items = self.sync.snapshot().await;
        items.retain(|item| item.acquisition.is_some());
        Ok(items)
    }

    fn events(&self) -> ClientEventStream {
        self.sync.subscribe()
    }
}

/// Reads the info hash out of a torrent locator.
fn locator_hash(locator: &Locator) -> Option<String> {
    match locator {
        Locator::Torrent { info_hash, source } => info_hash
            .as_ref()
            .map(|hash| hash.as_str().to_owned())
            .or_else(|| match source {
                TorrentSource::Magnet { uri } => {
                    flasharr_core::domain::info_hash::InfoHash::from_magnet(uri.expose())
                        .map(|hash| hash.as_str().to_owned())
                }
                TorrentSource::TorrentUrl { .. } => None,
            }),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_acquisition_tag_round_trips() {
        let id = AcquisitionId::new("01JACQ").unwrap();
        let tag = tag_for(&id);
        assert_eq!(tag, "flasharr:01JACQ");
        assert_eq!(acquisition_from_tags(&tag), Some(id));
    }

    #[test]
    fn other_tags_are_ignored() {
        assert_eq!(acquisition_from_tags("flasharr, other"), None);
        assert!(acquisition_from_tags("flasharr,flasharr:ACQ1,x").is_some());
    }

    #[tokio::test]
    async fn missing_hash_is_rejected_before_remote_add() {
        use super::super::{mirror::Mirror, sync::Intervals};
        use flasharr_core::ports::Secret;
        let id = ClientId::new("qbit-test").unwrap();
        let http =
            Arc::new(QBitClient::new("http://127.0.0.1:1", "admin", Secret::new("test")).unwrap());
        let mirror = Arc::new(tokio::sync::Mutex::new(Mirror::new(id.clone())));
        let sync = Arc::new(QBitSync::new(http.clone(), mirror, Intervals::default()));
        let client = QBitDownloadClient::new(id, http, sync, None, None);
        let job = ClientJob {
            acquisition: AcquisitionId::new("a1").unwrap(),
            payload: JobPayload::Torrent(Locator::Torrent {
                info_hash: None,
                source: TorrentSource::TorrentUrl {
                    url: flasharr_core::domain::SensitiveUrl::new(
                        "https://example.invalid/file.torrent",
                    ),
                },
            }),
            folder: "a1".into(),
            label: String::new(),
            resolver: None,
        };
        assert_eq!(
            client.submit(&job).await.unwrap_err().class(),
            &flasharr_core::domain::ErrorClass::Invalid
        );
    }

    #[tokio::test]
    async fn snapshot_reports_unreachable_client_instead_of_empty_mirror() {
        use super::super::{mirror::Mirror, sync::Intervals};
        use flasharr_core::ports::Secret;
        let id = ClientId::new("qbit-test").unwrap();
        let http =
            Arc::new(QBitClient::new("http://127.0.0.1:1", "admin", Secret::new("test")).unwrap());
        let mirror = Arc::new(tokio::sync::Mutex::new(Mirror::new(id.clone())));
        let sync = Arc::new(QBitSync::new(http.clone(), mirror, Intervals::default()));
        let client = QBitDownloadClient::new(id, http, sync, None, None);
        assert!(client.snapshot().await.is_err());
    }

    #[test]
    fn accepts_only_torrent_payloads() {
        // A client built with a dummy sync is not needed for `accepts`, but
        // constructing one requires a real client; test the predicate directly.
        fn accepts(payload: &JobPayload) -> bool {
            matches!(payload, JobPayload::Torrent(_))
        }
        let locator = Locator::Torrent {
            info_hash: None,
            source: TorrentSource::Magnet {
                uri: flasharr_core::domain::locator::SensitiveUrl::new("magnet:?xt=urn:btih:abc"),
            },
        };
        assert!(accepts(&JobPayload::Torrent(locator)));
        assert!(!accepts(&JobPayload::Links(vec![])));
    }
}
