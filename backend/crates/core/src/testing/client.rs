//! A fake download client with a live event stream.

use std::{collections::HashMap, sync::Mutex};

use async_trait::async_trait;
use futures_util::stream;
use tokio::sync::broadcast::{self, error::RecvError};

use crate::{
    domain::{
        ids::{AcquisitionId, ClientId},
        CoreError,
    },
    ports::{
        ClientCommand, ClientEvent, ClientEventStream, ClientItem, ClientJob, ClientRef,
        DownloadClient, JobPayload,
    },
};

use super::script::{lock, Recorder, Script};

/// A download client.
///
/// Unscripted `submit` behaves like the contract asks: the first job for an
/// acquisition gets a new reference, a second submit returns the same one.
/// Unscripted `control` succeeds and unscripted `snapshot` lists nothing.
/// [`FakeDownloadClient::emit`] feeds every stream returned by `events()`.
pub struct FakeDownloadClient {
    id: ClientId,
    accepts: fn(&JobPayload) -> bool,
    jobs: Mutex<HashMap<AcquisitionId, ClientRef>>,
    sender: broadcast::Sender<ClientEvent>,
    pub submits: Script<Result<ClientRef, CoreError>>,
    pub controls: Script<Result<(), CoreError>>,
    pub snapshots: Script<Result<Vec<ClientItem>, CoreError>>,
    pub submit_calls: Recorder<ClientJob>,
    pub control_calls: Recorder<(ClientRef, ClientCommand)>,
    pub snapshot_calls: Recorder<()>,
}

impl FakeDownloadClient {
    /// A client that accepts every payload.
    pub fn new(id: ClientId) -> Self {
        let (sender, _) = broadcast::channel(256);
        Self {
            id,
            accepts: |_| true,
            jobs: Mutex::new(HashMap::new()),
            sender,
            submits: Script::new(),
            controls: Script::new(),
            snapshots: Script::new(),
            submit_calls: Recorder::new(),
            control_calls: Recorder::new(),
            snapshot_calls: Recorder::new(),
        }
    }

    /// Decides which payloads this client takes.
    pub fn with_accepts(mut self, accepts: fn(&JobPayload) -> bool) -> Self {
        self.accepts = accepts;
        self
    }

    /// Sends an event to every open stream. Returns how many streams got it.
    pub fn emit(&self, event: ClientEvent) -> usize {
        self.sender.send(event).unwrap_or(0)
    }
}

#[async_trait]
impl DownloadClient for FakeDownloadClient {
    fn id(&self) -> ClientId {
        self.id.clone()
    }

    fn accepts(&self, payload: &JobPayload) -> bool {
        (self.accepts)(payload)
    }

    async fn submit(&self, job: &ClientJob) -> Result<ClientRef, CoreError> {
        self.submit_calls.record(job.clone());
        let mut jobs = lock(&self.jobs);
        if let Some(scripted) = self.submits.next() {
            if let Ok(reference) = &scripted {
                jobs.insert(job.acquisition.clone(), reference.clone());
            }
            return scripted;
        }
        let reference = jobs
            .entry(job.acquisition.clone())
            .or_insert_with(|| ClientRef {
                client: self.id.clone(),
                remote_id: job.acquisition.to_string(),
            });
        Ok(reference.clone())
    }

    async fn control(&self, item: &ClientRef, command: ClientCommand) -> Result<(), CoreError> {
        self.control_calls.record((item.clone(), command));
        self.controls.next().unwrap_or(Ok(()))
    }

    async fn snapshot(&self) -> Result<Vec<ClientItem>, CoreError> {
        self.snapshot_calls.record(());
        self.snapshots.next().unwrap_or_else(|| Ok(Vec::new()))
    }

    fn events(&self) -> ClientEventStream {
        let receiver = self.sender.subscribe();
        Box::pin(stream::unfold(receiver, |mut receiver| async move {
            loop {
                match receiver.recv().await {
                    Ok(event) => return Some((event, receiver)),
                    // A lagging subscriber misses events, as the contract allows.
                    Err(RecvError::Lagged(_)) => continue,
                    Err(RecvError::Closed) => return None,
                }
            }
        }))
    }
}

#[cfg(test)]
mod tests {
    use futures_util::StreamExt;

    use super::*;
    use crate::domain::{event::Progress, locator::SensitiveUrl, ErrorClass};
    use crate::ports::{ClientItemState, DirectLink};

    fn job(acquisition: &str) -> ClientJob {
        let link = DirectLink {
            url: SensitiveUrl::new("https://cdn/f"),
            file_name: "f.mkv".into(),
            size_bytes: Some(10),
            expires_at: None,
            reusable: false,
            checksum: None,
            headers: Vec::new(),
            stream_kind: crate::ports::DirectLinkKind::File,
        };
        ClientJob {
            acquisition: AcquisitionId::new(acquisition).unwrap(),
            payload: JobPayload::Links(vec![link]),
            folder: "movies".into(),
            label: "flasharr".into(),
            resolver: None,
            target: None,
            selected_files: Vec::new(),
        }
    }

    fn client() -> FakeDownloadClient {
        FakeDownloadClient::new(ClientId::new("engine").unwrap())
    }

    #[tokio::test]
    async fn submit_is_idempotent_per_acquisition_unless_scripted() {
        let client = client();
        let first = client.submit(&job("a1")).await.unwrap();
        let again = client.submit(&job("a1")).await.unwrap();
        let other = client.submit(&job("a2")).await.unwrap();
        assert_eq!(first, again);
        assert_ne!(first, other);

        client.submits.push(Err(CoreError::transient("busy")));
        let error = client.submit(&job("a3")).await.unwrap_err();
        assert_eq!(error.class(), &ErrorClass::Transient);
        assert_eq!(client.submit_calls.count(), 4);
    }

    #[tokio::test]
    async fn control_and_snapshot_are_scripted_and_recorded() {
        let client = client();
        let reference = client.submit(&job("a1")).await.unwrap();
        client.controls.push(Err(CoreError::not_found("gone")));
        let error = client
            .control(&reference, ClientCommand::Pause)
            .await
            .unwrap_err();
        assert_eq!(error.class(), &ErrorClass::NotFound);
        client
            .control(&reference, ClientCommand::Resume)
            .await
            .unwrap();
        assert_eq!(
            client.control_calls.last().unwrap(),
            (reference, ClientCommand::Resume)
        );

        assert!(client.snapshot().await.unwrap().is_empty());
        assert_eq!(client.snapshot_calls.count(), 1);
    }

    #[tokio::test]
    async fn every_stream_receives_emitted_events() {
        let client = client();
        let mut first = client.events();
        let mut second = client.events();
        let reference = ClientRef {
            client: client.id(),
            remote_id: "r".into(),
        };
        let item = ClientItem {
            files: Vec::new(),
            reference: reference.clone(),
            acquisition: None,
            state: ClientItemState::Downloading,
            progress: Progress {
                done_bytes: 5,
                total_bytes: Some(10),
                bytes_per_sec: 1,
            },
            content_path: None,
            title: None,
        };
        assert_eq!(client.emit(ClientEvent::Changed(item.clone())), 2);
        assert_eq!(client.emit(ClientEvent::Removed(reference.clone())), 2);
        assert_eq!(first.next().await, Some(ClientEvent::Changed(item.clone())));
        assert_eq!(
            first.next().await,
            Some(ClientEvent::Removed(reference.clone()))
        );
        assert_eq!(second.next().await, Some(ClientEvent::Changed(item)));
    }

    #[tokio::test]
    async fn accepts_is_configurable() {
        let client = client().with_accepts(|payload| matches!(payload, JobPayload::Links(_)));
        assert!(client.accepts(&job("a").payload));
        let torrent = JobPayload::Torrent(crate::domain::Locator::HostedFolder {
            url: SensitiveUrl::new("https://host/d"),
        });
        assert!(!client.accepts(&torrent));
    }
}
