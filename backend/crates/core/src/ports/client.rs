//! Download clients: the internal engine and any external clients.

use std::pin::Pin;

use async_trait::async_trait;
use futures_util::Stream;

use crate::domain::{
    event::Progress,
    ids::{AcquisitionId, ClientId, ProviderId},
    locator::Locator,
    media::Target,
    CoreError, ErrorClass,
};

use super::resolver::DirectLink;

/// What a client is asked to fetch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JobPayload {
    /// Plain HTTP links, for the internal engine.
    Links(Vec<DirectLink>),
    /// A torrent, for a torrent client.
    Torrent(Locator),
}

/// One job handed to a client.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientJob {
    pub acquisition: AcquisitionId,
    pub payload: JobPayload,
    /// Folder for the files, relative to the client's download root.
    pub folder: String,
    /// Label shown in the client, where it has one (for example a category).
    pub label: String,
    /// The resolver that produced the links, so the client can ask it for fresh
    /// ones when a link expires. `None` for payloads that need no resolver.
    pub resolver: Option<ProviderId>,
    /// Optional media target so torrent clients can restrict multi-file packs
    /// to only the requested episode or season.
    pub target: Option<Target>,
    /// Optional explicit torrent-relative file paths selected from a pack.
    pub selected_files: Vec<String>,
}

/// A client's handle for a job.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ClientRef {
    pub client: ClientId,
    /// The client's own id: an info hash for a torrent client, a job id for the engine.
    pub remote_id: String,
}

/// A control action on one job.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientCommand {
    Pause,
    Resume,
    Remove { delete_files: bool },
}

/// Where a job stands inside the client.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClientItemState {
    Queued,
    Downloading,
    Paused,
    /// All bytes are on disk. A torrent may still be seeding.
    Finished,
    /// The client gave up. `class` tells the supervisor whether to wait and
    /// retry, try the next plan step, or fail.
    Errored {
        message: String,
        class: ErrorClass,
    },
}

/// One file, identified by its path relative to the job's content folder.
/// Bytes represent the client's verified/received data, never allocated disk size.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientFileSnapshot {
    pub name: String,
    /// Stable metadata index, when the client exposes one.
    pub index: Option<usize>,
    pub total_bytes: Option<u64>,
    pub done_bytes: u64,
    pub selected: bool,
    /// Complete and safe for placement, independently of other files.
    pub ready: bool,
}

/// One job as the client reports it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientItem {
    pub reference: ClientRef,
    /// The acquisition, when the client can tell (from a tag or the job record).
    pub acquisition: Option<AcquisitionId>,
    pub state: ClientItemState,
    pub progress: Progress,
    /// Where the files are, as the client sees the path.
    pub content_path: Option<String>,
    /// Empty when the client cannot report truthful per-file progress.
    pub files: Vec<ClientFileSnapshot>,
    /// Display title resolved by the client (e.g. torrent metadata name).
    pub title: Option<String>,
}

/// Something that changed in a client.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClientEvent {
    Changed(ClientItem),
    Removed(ClientRef),
    /// The connection to the client was lost or came back.
    Health {
        healthy: bool,
        message: String,
    },
}

/// The stream returned by [`DownloadClient::events`].
pub type ClientEventStream = Pin<Box<dyn Stream<Item = ClientEvent> + Send + 'static>>;

/// One configured download client.
#[async_trait]
pub trait DownloadClient: Send + Sync {
    /// The configured instance.
    fn id(&self) -> ClientId;

    /// True when the client can take this payload (links, or torrents). Pure and cheap.
    fn accepts(&self, payload: &JobPayload) -> bool;

    /// Starts a job. Submitting the same acquisition again returns the existing
    /// reference instead of starting a second job.
    async fn submit(&self, job: &ClientJob) -> Result<ClientRef, CoreError>;

    /// Pauses, resumes or removes a job. `NotFound` when the client no longer has it.
    async fn control(&self, item: &ClientRef, command: ClientCommand) -> Result<(), CoreError>;

    /// Every job this client holds for Flasharr, for reconciliation at startup.
    async fn snapshot(&self) -> Result<Vec<ClientItem>, CoreError>;

    /// Changes from now on, for Flasharr's jobs only. Each call returns a new
    /// stream; a subscriber that falls behind may miss events and should call
    /// [`DownloadClient::snapshot`] again.
    fn events(&self) -> ClientEventStream;
}
