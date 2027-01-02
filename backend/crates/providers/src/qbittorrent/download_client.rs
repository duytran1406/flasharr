//! The `DownloadClient` port for one qBittorrent instance.
//!
//! Flasharr's own items are identified by a category and a tag on the torrent.
//! `snapshot` and `events` only report items that carry the `flasharr:<id>` tag,
//! so torrents the user added by hand never enter an acquisition's state.

use std::{sync::Arc, time::Duration};

use async_trait::async_trait;

use flasharr_core::{
    domain::{
        ids::{AcquisitionId, ClientId},
        locator::{decode_base64_bounded, Locator, TorrentSource, MAX_TORRENT_BYTES},
        media::Target,
        release::file_select::select_torrent_file_indices,
        CoreError,
    },
    ports::{
        ClientCommand, ClientEventStream, ClientItem, ClientJob, ClientRef, DownloadClient,
        JobPayload,
    },
};

use super::{
    cleaner::QBitCleaner,
    client::{AddOptions, AddOutcome, QBitClient, FLASHARR_TAG},
    sync::QBitSync,
};

const FILE_SELECT_MAX_ATTEMPTS: usize = 5;
const FILE_SELECT_POLL_DELAY: Duration = Duration::from_millis(200);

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

    fn add_options(&self, job: &ClientJob, pause_for_selection: bool) -> AddOptions {
        let mut tags = vec![FLASHARR_TAG.to_owned(), tag_for(&job.acquisition)];
        if !job.label.is_empty() && job.label != FLASHARR_TAG {
            tags.push(job.label.clone());
        }
        AddOptions {
            tags: Some(tags.join(",")),
            category: self.category.clone(),
            save_path: self.save_path.clone(),
            paused: pause_for_selection.then_some(true),
        }
    }

    /// The sync task that fills this client's mirror.
    pub fn sync(&self) -> Arc<QBitSync> {
        Arc::clone(&self.sync)
    }

    async fn adopt_duplicate(
        &self,
        remote_id: &str,
        acquisition: &AcquisitionId,
    ) -> Result<(), CoreError> {
        if let Ok(torrent) = self.client.torrent_info(remote_id).await {
            let stale: Vec<&str> = torrent
                .tags
                .split(',')
                .map(str::trim)
                .filter(|tag| tag.starts_with(ACQUISITION_TAG_PREFIX))
                .collect();
            if !stale.is_empty() {
                self.client.remove_tags(remote_id, &stale.join(",")).await?;
            }
        }
        self.client.add_tags(remote_id, &tag_for(acquisition)).await
    }

    async fn apply_file_selection(
        &self,
        remote_id: &str,
        job: &ClientJob,
    ) -> Result<(), CoreError> {
        for _ in 0..FILE_SELECT_MAX_ATTEMPTS {
            match self.client.torrent_files(remote_id).await {
                Ok(files) if !files.is_empty() => {
                    let paths: Vec<String> = files.iter().map(|f| f.name.clone()).collect();
                    if let Some(reason) = QBitCleaner::evaluate_files(&paths) {
                        tracing::warn!(hash = remote_id, %reason, "qBittorrent: blocking malicious/non-video torrent on submit");
                        let _ = self.client.delete_bulk(&[remote_id], true).await;
                        return Err(CoreError::permanent(reason));
                    }
                    match select_torrent_file_indices(
                        &paths,
                        job.target.as_ref(),
                        &job.selected_files,
                    ) {
                        Ok(Some(selected)) => {
                            let mut keep = Vec::new();
                            let mut skip = Vec::new();
                            for (idx, file) in files.iter().enumerate() {
                                let fid = usize::try_from(file.index.max(0)).unwrap_or(idx);
                                if selected.contains(&idx) {
                                    keep.push(fid);
                                } else {
                                    skip.push(fid);
                                }
                            }
                            if !skip.is_empty() {
                                if let Err(err) =
                                    self.client.set_file_priority(remote_id, &skip, 0).await
                                {
                                    tracing::warn!(hash = remote_id, %err, "qBittorrent: failed to skip unselected files");
                                }
                            }
                            if !keep.is_empty() {
                                if let Err(err) =
                                    self.client.set_file_priority(remote_id, &keep, 1).await
                                {
                                    tracing::warn!(hash = remote_id, %err, "qBittorrent: failed to prioritize selected files");
                                }
                            }
                        }
                        Ok(None) => {}
                        Err(reason) => {
                            tracing::warn!(hash = remote_id, %reason, "qBittorrent: file selection matched no files; downloading all");
                        }
                    }
                    let _ = self.client.resume(remote_id).await;
                    return Ok(());
                }
                Ok(_) | Err(_) => tokio::time::sleep(FILE_SELECT_POLL_DELAY).await,
            }
        }
        tracing::warn!(
            hash = remote_id,
            "qBittorrent: metadata not ready for file selection; resuming full torrent"
        );
        let _ = self.client.resume(remote_id).await;
        Ok(())
    }

    async fn resolve_qbit_hashes(&self, remote_id: &str) -> Vec<String> {
        let target = remote_id.trim().to_ascii_lowercase();
        let mut hashes = vec![target.clone()];
        if let Ok(torrents) = self.client.torrents_by_tag(FLASHARR_TAG).await {
            for torrent in torrents {
                let t_hash = torrent.hash.trim().to_ascii_lowercase();
                let matches = t_hash == target
                    || torrent.infohash_v1.trim().eq_ignore_ascii_case(&target)
                    || torrent.infohash_v2.trim().eq_ignore_ascii_case(&target);
                if matches && !t_hash.is_empty() && !hashes.contains(&t_hash) {
                    hashes.push(t_hash);
                }
            }
        }
        hashes
    }
}

/// The tag that identifies one acquisition's torrent.
pub fn tag_for(acquisition: &AcquisitionId) -> String {
    format!("{ACQUISITION_TAG_PREFIX}{acquisition}")
}

/// The prefix of a per-acquisition tag (`flasharr:<id>`).
const ACQUISITION_TAG_PREFIX: &str = "flasharr:";

/// The acquisition id in a torrent's tags, if it has one.
pub fn acquisition_from_tags(tags: &str) -> Option<AcquisitionId> {
    tags.split(',').find_map(|tag| {
        tag.trim()
            .strip_prefix(ACQUISITION_TAG_PREFIX)
            .and_then(|id| AcquisitionId::new(id).ok())
    })
}

fn needs_file_selection(job: &ClientJob) -> bool {
    !job.selected_files.is_empty()
        || matches!(
            job.target,
            Some(Target::Episode { .. } | Target::Season { .. })
        )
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
        let remote_id = locator_hash(locator).ok_or_else(|| {
            CoreError::invalid("qBittorrent needs an info hash to track the torrent")
        })?;
        let select_files = needs_file_selection(job)
            && matches!(
                locator,
                Locator::Torrent {
                    source: TorrentSource::TorrentBytes { .. },
                    ..
                }
            );
        let options = self.add_options(job, select_files);
        let outcome = match locator {
            Locator::Torrent {
                source: TorrentSource::Magnet { uri },
                ..
            } => self.client.add_by_url(uri.expose(), &options).await?,
            Locator::Torrent {
                source: TorrentSource::TorrentUrl { url },
                ..
            } => self.client.add_by_url(url.expose(), &options).await?,
            Locator::Torrent {
                source:
                    TorrentSource::TorrentBytes {
                        bytes_base64,
                        filename,
                    },
                ..
            } => {
                let bytes = decode_base64_bounded(bytes_base64, MAX_TORRENT_BYTES)?;
                let name = filename.as_deref().unwrap_or("flasharr.torrent");
                self.client.add_by_file(bytes, name, &options).await?
            }
            Locator::DebridItem { .. }
            | Locator::HostedFile { .. }
            | Locator::HostedFolder { .. }
            | Locator::Stream { .. } => {
                return Err(CoreError::invalid(
                    "qBittorrent cannot take this locator as a torrent",
                ))
            }
        };
        if outcome == AddOutcome::Duplicate {
            self.adopt_duplicate(&remote_id, &job.acquisition).await?;
        }
        if select_files {
            self.apply_file_selection(&remote_id, job).await?;
        }
        self.sync.poke();
        Ok(ClientRef {
            client: self.id.clone(),
            remote_id,
        })
    }

    async fn control(&self, item: &ClientRef, command: ClientCommand) -> Result<(), CoreError> {
        let res = match command {
            ClientCommand::Pause => self.client.pause(&item.remote_id).await,
            ClientCommand::Resume => self.client.resume(&item.remote_id).await,
            ClientCommand::Remove { delete_files } => {
                let hashes = self.resolve_qbit_hashes(&item.remote_id).await;
                let refs: Vec<&str> = hashes.iter().map(String::as_str).collect();
                let res = self.client.delete_bulk(&refs, delete_files).await;
                if res.is_ok() {
                    tracing::info!(
                        client = %self.id,
                        hashes = ?hashes,
                        delete_files,
                        "qBittorrent: removed torrent(s)"
                    );
                }
                res
            }
        };
        self.sync.poke();
        res
    }

    /// Flasharr's own items only: those carrying a `flasharr:<id>` tag.
    async fn snapshot(&self) -> Result<Vec<ClientItem>, CoreError> {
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
                TorrentSource::TorrentUrl { .. } | TorrentSource::TorrentBytes { .. } => None,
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
        let id = ClientId::new("qbit-test").unwrap();
        let http = Arc::new(QBitClient::without_auth("http://127.0.0.1:1").unwrap());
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
            target: None,
            selected_files: Vec::new(),
        };
        assert_eq!(
            client.submit(&job).await.unwrap_err().class(),
            &flasharr_core::domain::ErrorClass::Invalid
        );
    }

    #[tokio::test]
    async fn snapshot_reports_unreachable_client_instead_of_empty_mirror() {
        use super::super::{mirror::Mirror, sync::Intervals};
        let id = ClientId::new("qbit-test").unwrap();
        let http = Arc::new(QBitClient::without_auth("http://127.0.0.1:1").unwrap());
        let mirror = Arc::new(tokio::sync::Mutex::new(Mirror::new(id.clone())));
        let sync = Arc::new(QBitSync::new(http.clone(), mirror, Intervals::default()));
        let client = QBitDownloadClient::new(id, http, sync, None, None);
        assert!(client.snapshot().await.is_err());
    }

    #[tokio::test]
    async fn remove_resolves_hybrid_torrent_hash_via_infohash_v1() {
        use super::super::{mirror::Mirror, sync::Intervals};
        use axum::{
            extract::Query,
            routing::{get, post},
            Json, Router,
        };
        use std::collections::HashMap;
        use tokio::sync::Mutex;

        let captured = Arc::new(Mutex::new(String::new()));
        let captured_clone = Arc::clone(&captured);
        let app = Router::new()
            .route(
                "/api/v2/torrents/info",
                get(|Query(_q): Query<HashMap<String, String>>| async {
                    Json(serde_json::json!([{
                        "hash": "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
                        "infohash_v1": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
                        "infohash_v2": "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
                        "tags": "flasharr,flasharr:a1"
                    }]))
                }),
            )
            .route(
                "/api/v2/torrents/delete",
                post(move |body: String| {
                    let captured = Arc::clone(&captured_clone);
                    async move {
                        *captured.lock().await = body;
                        "Ok."
                    }
                }),
            );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let id = ClientId::new("qbit-test").unwrap();
        let http = Arc::new(QBitClient::without_auth(&format!("http://{addr}")).unwrap());
        let mirror = Arc::new(tokio::sync::Mutex::new(Mirror::new(id.clone())));
        let sync = Arc::new(QBitSync::new(http.clone(), mirror, Intervals::default()));
        let client = QBitDownloadClient::new(id.clone(), http, sync, None, None);

        client
            .control(
                &ClientRef {
                    client: id,
                    remote_id: "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".to_owned(),
                },
                ClientCommand::Remove { delete_files: true },
            )
            .await
            .unwrap();

        let body = captured.lock().await.clone();
        assert!(
            body.contains("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"),
            "{body}"
        );
        assert!(
            body.contains("bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"),
            "{body}"
        );
        assert!(body.contains("deleteFiles=true"), "{body}");
    }

    #[tokio::test]
    async fn magnet_submit_does_not_pause_for_selection() {
        use super::super::{mirror::Mirror, sync::Intervals};
        use axum::{routing::post, Router};
        use tokio::sync::Mutex;

        let captured = Arc::new(Mutex::new(String::new()));
        let captured_clone = Arc::clone(&captured);
        let app = Router::new().route(
            "/api/v2/torrents/add",
            post(move |body: String| {
                let captured = Arc::clone(&captured_clone);
                async move {
                    *captured.lock().await = body;
                    "Ok."
                }
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let id = ClientId::new("qbit-test").unwrap();
        let http = Arc::new(QBitClient::without_auth(&format!("http://{addr}")).unwrap());
        let mirror = Arc::new(tokio::sync::Mutex::new(Mirror::new(id.clone())));
        let sync = Arc::new(QBitSync::new(http.clone(), mirror, Intervals::default()));
        let client = QBitDownloadClient::new(id, http, sync, None, None);
        let hash = "52dac0bbaf24e54c167a07fde4b894e7e7bd5406";
        let job = ClientJob {
            acquisition: AcquisitionId::new("a1").unwrap(),
            payload: JobPayload::Torrent(Locator::Torrent {
                info_hash: Some(flasharr_core::domain::info_hash::InfoHash::parse(hash).unwrap()),
                source: TorrentSource::Magnet {
                    uri: flasharr_core::domain::SensitiveUrl::new(format!(
                        "magnet:?xt=urn:btih:{hash}"
                    )),
                },
            }),
            folder: "a1".into(),
            label: String::new(),
            resolver: None,
            target: Some(Target::Season { season: 1 }),
            selected_files: Vec::new(),
        };

        client.submit(&job).await.unwrap();
        let body = captured.lock().await.clone();
        assert!(!body.contains("paused=true"), "{body}");
        assert!(!body.contains("stopped=true"), "{body}");
    }
}
