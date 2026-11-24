//! The native BitTorrent executor (M11 T-B2, ADR-0018).
//!
//! One embedded librqbit `Session` per process serves every torrent job:
//! resolve (metadata) → download into the engine's download-root staging
//! folder → placement reuses the engine's existing Placing/Importing steps.
//! rqbit's own piece storage is the resume data; the engine persists only
//! what the acquisition store already holds (progress), never piece state.

use std::{path::PathBuf, sync::Arc};

use flasharr_core::ports::JobPayload;
use librqbit::{
    AddTorrent, AddTorrentOptions, AddTorrentResponse, ListenerOptions, ManagedTorrent, Session,
    SessionOptions,
};

/// The handle type for one managed torrent.
type ManagedTorrentHandle = Arc<ManagedTorrent>;
use tokio_util::sync::CancellationToken;

use crate::retry::Failure;

/// The embedded BitTorrent engine. Cheap to clone: one session behind Arcs.
#[derive(Clone)]
pub struct Bt {
    session: Arc<Session>,
    /// Where staging folders live: download root + acquisition folder.
    download_root: PathBuf,
    cancel: CancellationToken,
}

impl Bt {
    /// Starts the session. The listener is optional in tests; production
    /// binds an ephemeral port so peers can dial in.
    pub async fn start(download_root: PathBuf, cancel: CancellationToken) -> Result<Self, Failure> {
        let mut options = SessionOptions {
            cancellation_token: Some(cancel.clone()),
            ..SessionOptions::default()
        };
        options.listen = Some(ListenerOptions::default());
        let session = Session::new_with_opts(download_root.clone(), options)
            .await
            .map_err(|error| {
                tracing::error!(%error, "the BitTorrent engine cannot start");
                Failure::Local {
                    kind: std::io::ErrorKind::Other,
                    path: download_root.clone(),
                    action: "start the BitTorrent engine",
                }
            })?;
        Ok(Self {
            session,
            download_root,
            cancel,
        })
    }

    /// Adds one torrent job, resolving metadata for magnets, and waits for
    /// the download. `Ok` when every selected file is in the staging folder.
    pub async fn run(&self, job_payload: &JobPayload, folder: &str) -> Result<(), Failure> {
        let (add, only_files) = match job_payload {
            JobPayload::Torrent(locator) => (add_for(locator)?, None),
            other => {
                return Err(Failure::InvalidPath(format!(
                    "the torrent engine takes torrent payloads, got {other:?}"
                )));
            }
        };
        let handle = self.add(add, folder, only_files).await?;
        tokio::select! {
            () = self.cancel.cancelled() => Err(Failure::Cancelled),
            checked = handle.wait_until_completed() => checked.map_err(|error| {
                tracing::warn!(%error, "the torrent failed");
                Failure::BodyInterrupted
            }),
        }
        .map(|()| ())
    }

    /// Bytes on disk for this torrent, from rqbit's checked/piece state.
    /// `total` is the selected size; the runner feeds these to the progress
    /// tracker through the job's counters.
    pub fn progress_of(&self, handle: &ManagedTorrentHandle) -> (u64, u64) {
        let stats = handle.stats();
        (stats.progress_bytes, stats.total_bytes)
    }

    /// The handle of a running torrent, for progress sampling.
    pub async fn handle(
        &self,
        payload: &JobPayload,
        folder: &str,
    ) -> Result<Option<ManagedTorrentHandle>, Failure> {
        let (add, only_files) = match payload {
            JobPayload::Torrent(locator) => (add_for(locator)?, None),
            _ => return Ok(None),
        };
        match self
            .session
            .add_torrent(add, Some(self.options(folder, only_files)))
            .await
        {
            Ok(response) => Ok(response.into_handle()),
            Err(error) => {
                tracing::debug!(%error, "torrent not addable for a handle");
                Ok(None)
            }
        }
    }

    async fn add(
        &self,
        add: AddTorrent<'_>,
        folder: &str,
        only_files: Option<Vec<usize>>,
    ) -> Result<ManagedTorrentHandle, Failure> {
        match self
            .session
            .add_torrent(add, Some(self.options(folder, only_files)))
            .await
            .map_err(|error| add_error(&error))?
        {
            AddTorrentResponse::Added(_, handle)
            | AddTorrentResponse::AlreadyManaged(_, handle) => Ok(handle),
            AddTorrentResponse::ListOnly(_) => Err(Failure::InvalidPath(
                "list-only torrents carry nothing to download".to_owned(),
            )),
        }
    }

    fn options(&self, folder: &str, only_files: Option<Vec<usize>>) -> AddTorrentOptions {
        AddTorrentOptions {
            overwrite: true,
            // One staging sub-folder per acquisition, under the download root.
            output_folder: Some(
                self.download_root
                    .join(sanitize(folder))
                    .display()
                    .to_string(),
            ),
            only_files,
            ..AddTorrentOptions::default()
        }
    }
}

/// Turns a locator into what `add_torrent` takes: a magnet URI or the bytes
/// of a fetched .torrent file.
fn add_for(
    locator: &flasharr_core::domain::locator::Locator,
) -> Result<AddTorrent<'static>, Failure> {
    use flasharr_core::domain::locator::{Locator, TorrentSource};
    match locator {
        Locator::Torrent {
            source: TorrentSource::Magnet { uri },
            ..
        } => Ok(AddTorrent::Url(uri.expose().to_owned().into())),
        Locator::Torrent {
            source: TorrentSource::TorrentUrl { url },
            ..
        } => {
            // Fetching the .torrent bytes is a blocking-style call the
            // session itself performs for URL sources.
            Ok(AddTorrent::Url(url.expose().to_owned().into()))
        }
        other => Err(Failure::InvalidPath(format!(
            "not a torrent locator: {other:?}"
        ))),
    }
}

fn add_error(error: &impl std::fmt::Display) -> Failure {
    tracing::debug!(%error, "the torrent could not be added");
    Failure::InvalidPath(error.to_string())
}

/// A folder name is one path component under the staging root.
fn sanitize(folder: &str) -> String {
    let cleaned: String = folder
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.is_empty() {
        "torrent".to_owned()
    } else {
        cleaned
    }
}
