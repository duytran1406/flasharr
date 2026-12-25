//! The native BitTorrent executor (M11 T-B2, ADR-0018).
//!
//! One embedded librqbit `Session` per process serves every torrent job:
//! resolve (metadata) → download into the engine's download-root staging
//! folder → placement reuses the engine's existing Placing/Importing steps.
//! rqbit's own piece storage is the resume data; the engine persists only
//! what the acquisition store already holds (progress), never piece state.

use std::{
    path::{Component, Path, PathBuf},
    sync::Arc,
};

use flasharr_core::{
    domain::{
        locator::{decode_base64_bounded, Locator, TorrentSource, MAX_TORRENT_BYTES},
        media::Target,
    },
    ports::{ClientFileSnapshot, JobPayload},
};
use librqbit::{
    api::TorrentIdOrHash, AddTorrent, AddTorrentOptions, AddTorrentResponse, ListenerOptions,
    Magnet, ManagedTorrent, Session, SessionOptions,
};
use tokio_util::sync::CancellationToken;

use crate::retry::Failure;

/// The handle type for one managed torrent.
pub type ManagedTorrentHandle = Arc<ManagedTorrent>;

/// The embedded BitTorrent engine. Cheap to clone: one session behind Arcs.
#[derive(Clone)]
pub struct Bt {
    session: Arc<Session>,
    /// Fallback staging root when a caller supplies a relative folder name.
    /// Engine jobs carry their own dynamic `<download_root>/<folder>` path.
    download_root: PathBuf,
    cancel: CancellationToken,
}

impl Bt {
    /// Starts the session. Production binds an ephemeral port so peers can
    /// dial in.
    pub async fn start(download_root: PathBuf, cancel: CancellationToken) -> Result<Self, Failure> {
        let options = SessionOptions {
            listen: Some(ListenerOptions::default()),
            ..SessionOptions::default()
        };
        Self::start_with_options(download_root, options, cancel).await
    }

    /// Starts the session with explicit `SessionOptions` (used by offline unit
    /// tests that disable DHT and external tracker announces).
    pub async fn start_with_options(
        download_root: PathBuf,
        mut options: SessionOptions,
        cancel: CancellationToken,
    ) -> Result<Self, Failure> {
        options.cancellation_token = Some(cancel.clone());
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

    /// Resolves the target `output_folder` for a torrent job.
    ///
    /// When `folder` is an absolute path (as constructed by `Job::from_client_job`
    /// from the engine's current `download_root` after `apply_settings`), that
    /// directory is used directly so updating `download_root` in Settings takes
    /// effect immediately for subsequent torrent jobs. Relative folder names
    /// resolve under the initial `download_root`. Any `..` traversal is rejected.
    pub fn resolve_output_folder(&self, folder: &str) -> Result<PathBuf, Failure> {
        let trimmed = folder.trim();
        let path = Path::new(trimmed);
        let mut clean = PathBuf::new();
        let mut has_normal = false;
        for component in path.components() {
            match component {
                Component::RootDir => clean.push(Path::new("/")),
                Component::Normal(part) => {
                    clean.push(part);
                    has_normal = true;
                }
                Component::CurDir => {}
                Component::ParentDir | Component::Prefix(_) => {
                    return Err(Failure::InvalidPath(format!(
                        "The torrent folder \"{folder}\" must not leave its download root."
                    )));
                }
            }
        }
        if path.is_absolute() {
            if !has_normal {
                return Err(Failure::InvalidPath(
                    "The torrent output folder cannot be the filesystem root.".to_owned(),
                ));
            }
            Ok(clean)
        } else if has_normal {
            Ok(self.download_root.join(clean))
        } else {
            Ok(self.download_root.join("torrent"))
        }
    }

    /// Adds (or attaches to) one torrent job in the session and returns its
    /// session ID and handle so the caller can wait and sample progress without
    /// calling `add_torrent` again.
    pub async fn add_job(
        &self,
        job_payload: &JobPayload,
        folder: &str,
    ) -> Result<(usize, ManagedTorrentHandle), Failure> {
        self.add_job_for_target(job_payload, folder, None).await
    }

    /// Adds a torrent job scoped to an optional media [`Target`], restricting
    /// multi-file packs to only the requested episode or season via `only_files_regex`.
    pub async fn add_job_for_target(
        &self,
        job_payload: &JobPayload,
        folder: &str,
        target: Option<&Target>,
    ) -> Result<(usize, ManagedTorrentHandle), Failure> {
        let locator = match job_payload {
            JobPayload::Torrent(locator) => locator,
            other => {
                return Err(Failure::InvalidPath(format!(
                    "the torrent engine takes torrent payloads, got {other:?}"
                )));
            }
        };
        let output_folder = self.resolve_output_folder(folder)?;
        let regex = only_files_regex_for_target(target);
        match self
            .add_locator(locator, &output_folder, None, regex.clone())
            .await
        {
            Ok(ok) => Ok(ok),
            Err(err @ Failure::InvalidPath(_))
                if regex.is_some()
                    && format!("{err:?}").contains("none of the filenames match") =>
            {
                // Single-file episode torrents with unconventional names (e.g. anime)
                // should still proceed; multi-file packs with zero matching files must fail.
                if self.is_single_video_torrent(locator).await {
                    self.add_locator(locator, &output_folder, None, None).await
                } else {
                    Err(err)
                }
            }
            Err(err) => Err(err),
        }
    }

    /// Waits until a managed torrent finishes downloading or either the
    /// session's shutdown token or the job's `cancel` token fires.
    pub async fn wait_for(
        &self,
        handle: &ManagedTorrentHandle,
        cancel: &CancellationToken,
    ) -> Result<(), Failure> {
        tokio::select! {
            () = self.cancel.cancelled() => {
                let _ = self.session.pause(handle).await;
                Err(Failure::Cancelled)
            }
            () = cancel.cancelled() => {
                let _ = self.session.pause(handle).await;
                Err(Failure::Cancelled)
            }
            checked = handle.wait_until_completed() => checked.map_err(|error| {
                tracing::warn!(%error, "the torrent failed");
                Failure::BodyInterrupted
            }),
        }
    }

    /// Removes a managed torrent from the `librqbit` session (stopping peer
    /// transfers and optionally deleting its files).
    pub async fn remove_job(&self, payload: &JobPayload, folder: &str, delete_files: bool) {
        if let Some(handle) = self.handle(payload, folder) {
            let _ = self
                .session
                .delete(TorrentIdOrHash::Id(handle.id()), delete_files)
                .await;
        }
    }

    /// Adds one torrent job, resolving metadata for magnets, and waits for
    /// the download. `Ok` when every selected file is in the staging folder.
    pub async fn run(&self, job_payload: &JobPayload, folder: &str) -> Result<(), Failure> {
        let (_, handle) = self.add_job(job_payload, folder).await?;
        self.wait_for(&handle, &self.cancel).await
    }

    /// Bytes on disk for this torrent, from rqbit's checked/piece state.
    /// `total` is the selected size; the runner feeds these to the progress
    /// tracker through the job's counters.
    pub fn progress_of(&self, handle: &ManagedTorrentHandle) -> (u64, u64) {
        let stats = handle.stats();
        (stats.progress_bytes, stats.total_bytes)
    }

    /// Per-file payload covered by verified torrent pieces. Initializing stats have
    /// no verified file counters yet; do not turn their checked-byte total into progress.
    pub fn files_of(&self, handle: &ManagedTorrentHandle) -> Vec<ClientFileSnapshot> {
        let stats = handle.stats();
        let selected = handle.only_files();
        let metadata = handle.metadata.load();
        let Some(metadata) = metadata.as_ref() else {
            return Vec::new();
        };
        metadata
            .file_infos
            .iter()
            .enumerate()
            .filter_map(|(index, file)| {
                // Metadata paths are a trust boundary, even though rqbit validates them too.
                let name = file.relative_filename.to_str()?;
                if name.is_empty()
                    || file
                        .relative_filename
                        .components()
                        .any(|part| !matches!(part, Component::Normal(_)))
                {
                    return None;
                }
                Some(file_snapshot(
                    name,
                    index,
                    file.len,
                    stats.file_progress.get(index).copied(),
                    selected.as_deref(),
                ))
            })
            .collect()
    }

    /// Uploaded bytes and selected payload size for post-completion seeding goals.
    pub fn seed_stats_of(&self, handle: &ManagedTorrentHandle) -> (u64, u64) {
        let stats = handle.stats();
        (stats.uploaded_bytes, stats.total_bytes)
    }

    /// Queries an active `ManagedTorrent` directly by its session ID without
    /// invoking `add_torrent`.
    pub fn handle_by_id(&self, id: usize) -> Option<ManagedTorrentHandle> {
        self.session.get(TorrentIdOrHash::Id(id))
    }

    /// Queries an active `ManagedTorrent` in the session by info-hash (from
    /// the locator or magnet URI) or resolved `output_folder`, never calling
    /// `add_torrent`.
    pub fn handle(&self, payload: &JobPayload, folder: &str) -> Option<ManagedTorrentHandle> {
        let JobPayload::Torrent(locator) = payload else {
            return None;
        };
        if let Some(hash) = torrent_hash(locator) {
            if let Some(handle) = self.session.get(hash) {
                return Some(handle);
            }
        }
        let target = self.resolve_output_folder(folder).ok()?;
        self.session.with_torrents(|torrents| {
            for (_, handle) in torrents {
                if handle.output_folder() == target {
                    return Some(handle.clone());
                }
            }
            None
        })
    }

    async fn is_single_video_torrent(&self, locator: &Locator) -> bool {
        let Ok(add) = add_for(locator) else {
            return false;
        };
        let opts = AddTorrentOptions {
            list_only: true,
            ..AddTorrentOptions::default()
        };
        let Ok(AddTorrentResponse::ListOnly(listed)) =
            self.session.add_torrent(add, Some(opts)).await
        else {
            return false;
        };
        let videos = listed
            .info
            .iter_file_details()
            .filter(|fd| {
                let lower = fd.filename.to_string().to_ascii_lowercase();
                [
                    ".mkv", ".mp4", ".avi", ".mov", ".m4v", ".ts", ".wmv", ".webm",
                ]
                .iter()
                .any(|ext| lower.ends_with(ext))
            })
            .count();
        videos <= 1
    }

    async fn add_locator(
        &self,
        locator: &Locator,
        output_folder: &Path,
        only_files: Option<Vec<usize>>,
        only_files_regex: Option<String>,
    ) -> Result<(usize, ManagedTorrentHandle), Failure> {
        let response = self
            .session
            .add_torrent(
                add_for(locator)?,
                Some(self.options(output_folder, only_files.clone(), only_files_regex.clone())),
            )
            .await
            .map_err(|error| add_error(&error))?;
        match response {
            AddTorrentResponse::Added(id, handle) => Ok((id, handle)),
            AddTorrentResponse::AlreadyManaged(id, handle) => {
                if handle.output_folder() == output_folder {
                    if handle.is_paused() {
                        let _ = self.session.unpause(&handle).await;
                    }
                    return Ok((id, handle));
                }
                // Detach the stale entry (preserving any files on disk) so a
                // re-submitted torrent under a newly configured download_root
                // writes to the new target folder.
                let _ = self.session.delete(TorrentIdOrHash::Id(id), false).await;
                match self
                    .session
                    .add_torrent(
                        add_for(locator)?,
                        Some(self.options(output_folder, only_files, only_files_regex)),
                    )
                    .await
                    .map_err(|error| add_error(&error))?
                {
                    AddTorrentResponse::Added(new_id, new_handle)
                    | AddTorrentResponse::AlreadyManaged(new_id, new_handle) => {
                        Ok((new_id, new_handle))
                    }
                    AddTorrentResponse::ListOnly(_) => Err(Failure::InvalidPath(
                        "list-only torrents carry nothing to download".to_owned(),
                    )),
                }
            }
            AddTorrentResponse::ListOnly(_) => Err(Failure::InvalidPath(
                "list-only torrents carry nothing to download".to_owned(),
            )),
        }
    }

    fn options(
        &self,
        output_folder: &Path,
        only_files: Option<Vec<usize>>,
        only_files_regex: Option<String>,
    ) -> AddTorrentOptions {
        AddTorrentOptions {
            overwrite: true,
            output_folder: Some(output_folder.display().to_string()),
            only_files,
            only_files_regex,
            ..AddTorrentOptions::default()
        }
    }
}

/// Regex passed to `librqbit` (`only_files_regex`) so multi-file season/series
/// packs only download the video file(s) matching the requested episode or season.
pub(crate) fn only_files_regex_for_target(target: Option<&Target>) -> Option<String> {
    let video_ext = r"\.(?:mkv|mp4|avi|mov|m4v|ts|wmv|webm)$";
    let end_with_video = format!(r"(?:{video_ext}|[^0-9].*{video_ext})");
    match target? {
        Target::Episode { season, episode } => Some(format!(
            r"(?i)(?:^|[^a-z0-9])(?:s0*{season}\s*[._ -]*e0*{episode}|0*{season}x0*{episode}){end_with_video}"
        )),
        Target::Season { season } => Some(format!(
            r"(?i)(?:^|[^a-z0-9])(?:s0*{season}|season[\s._-]*0*{season}|0*{season}x[0-9]{{1,3}}){end_with_video}"
        )),
        Target::Movie => None,
    }
}

/// Extracts a `TorrentIdOrHash::Hash` from a torrent locator when known
/// upfront (explicit `info_hash` or a `magnet:` URI).
fn torrent_hash(locator: &Locator) -> Option<TorrentIdOrHash> {
    if let Some(hash) = locator.info_hash() {
        if let Ok(parsed) = TorrentIdOrHash::parse(hash.as_str()) {
            return Some(parsed);
        }
    }
    if let Locator::Torrent {
        source: TorrentSource::Magnet { uri },
        ..
    } = locator
    {
        if let Ok(magnet) = Magnet::parse(uri.expose()) {
            if let Some(id20) = magnet.as_id20() {
                return Some(TorrentIdOrHash::Hash(id20));
            }
        }
    }
    None
}

/// Turns a locator into what `add_torrent` takes: a magnet URI, the URL of a
/// `.torrent` file, or decoded `.torrent` file bytes.
fn add_for(locator: &Locator) -> Result<AddTorrent<'static>, Failure> {
    match locator {
        Locator::Torrent {
            source: TorrentSource::Magnet { uri },
            ..
        } => Ok(AddTorrent::Url(uri.expose().to_owned().into())),
        Locator::Torrent {
            source: TorrentSource::TorrentUrl { url },
            ..
        } => Ok(AddTorrent::Url(url.expose().to_owned().into())),
        Locator::Torrent {
            source: TorrentSource::TorrentBytes { bytes_base64, .. },
            ..
        } => {
            let bytes = decode_base64_bounded(bytes_base64, MAX_TORRENT_BYTES)
                .map_err(|error| Failure::InvalidPath(error.message().to_owned()))?;
            Ok(AddTorrent::TorrentFileBytes(bytes.into()))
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

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use std::{
        net::SocketAddr,
        sync::atomic::{AtomicUsize, Ordering},
    };

    use flasharr_core::domain::{info_hash::InfoHash, locator::SensitiveUrl};
    use librqbit::{
        create_torrent, spawn_utils::BlockingSpawner, CreateTorrentOptions, ListenerMode,
    };
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
    };

    use super::*;

    fn offline_options(listen: Option<SocketAddr>) -> SessionOptions {
        SessionOptions {
            disable_trackers: true,
            dht: None,
            listen: listen.map(|listen_addr| ListenerOptions {
                mode: ListenerMode::TcpOnly,
                listen_addr,
                ..ListenerOptions::default()
            }),
            ..SessionOptions::default()
        }
    }

    #[tokio::test]
    async fn resolve_output_folder_uses_dynamic_job_root_and_rejects_traversal() {
        let boot_dir = tempfile::tempdir().unwrap();
        let cancel = CancellationToken::new();
        let bt = Bt::start_with_options(
            boot_dir.path().to_path_buf(),
            offline_options(None),
            cancel.clone(),
        )
        .await
        .unwrap();

        // Dynamic absolute path from a job submitted after download_root changed.
        let updated_root = PathBuf::from("/mnt/updated-downloads/acq-99");
        assert_eq!(
            bt.resolve_output_folder(&updated_root.display().to_string())
                .unwrap(),
            updated_root
        );

        // Relative folder falls back to initial download_root.
        assert_eq!(
            bt.resolve_output_folder("acq-rel").unwrap(),
            boot_dir.path().join("acq-rel")
        );

        // Traversal and bare root are rejected.
        assert!(matches!(
            bt.resolve_output_folder("/mnt/updated/../etc"),
            Err(Failure::InvalidPath(_))
        ));
        assert!(matches!(
            bt.resolve_output_folder("../outside"),
            Err(Failure::InvalidPath(_))
        ));
        assert!(matches!(
            bt.resolve_output_folder("/"),
            Err(Failure::InvalidPath(_))
        ));
        cancel.cancel();
    }

    #[test]
    fn only_files_regex_for_target_filters_episode_and_season_videos() {
        let ep_re = regex::Regex::new(
            &only_files_regex_for_target(Some(&Target::Episode {
                season: 1,
                episode: 1,
            }))
            .unwrap(),
        )
        .unwrap();
        assert!(ep_re.is_match(
            "Season 01/The Penguins of Madagascar (2008) S01E01 - Gone in a Flash.1080p.mkv"
        ));
        assert!(ep_re.is_match("Penguins.S01E01.mkv"));
        assert!(ep_re.is_match("Penguins.1x01.mkv"));
        assert!(ep_re.is_match("Penguins.01x01.mkv"));
        assert!(!ep_re
            .is_match("Season 01/The Penguins of Madagascar (2008) S01E01 - Gone in a Flash.srt"));
        assert!(!ep_re.is_match(
            "Season 01/The Penguins of Madagascar (2008) S01E10 - Assault and Batteries.mkv"
        ));
        assert!(!ep_re
            .is_match("Season 02/The Penguins of Madagascar (2008) S02E01 - The Red Squirrel.mkv"));

        let season_re = regex::Regex::new(
            &only_files_regex_for_target(Some(&Target::Season { season: 1 })).unwrap(),
        )
        .unwrap();
        assert!(season_re.is_match("Season 01/Penguins.S01E01.mkv"));
        assert!(season_re.is_match("Season 01/Penguins.S01E48.mp4"));
        assert!(!season_re.is_match("Season 02/Penguins.S02E01.mkv"));
        assert!(!season_re.is_match("Season 10/Penguins.S10E01.mkv"));
        assert!(!season_re.is_match("Season 01/Penguins.S01E01.nfo"));

        assert!(only_files_regex_for_target(Some(&Target::Movie)).is_none());
        assert!(only_files_regex_for_target(None).is_none());
    }

    #[test]
    fn add_for_decodes_uploaded_torrent_bytes_and_rejects_bad_base64() {
        let valid_locator = Locator::Torrent {
            info_hash: InfoHash::parse("6eaf2d89d7a8e1ea1c640340f6b49e9126cc3df1").ok(),
            source: TorrentSource::TorrentBytes {
                bytes_base64: "ZDQ6aW5mb2Q2Omxlbmd0aGkxMjNlNDpuYW1lNDp0ZXN0ZWU=".to_owned(),
                filename: Some("test.torrent".to_owned()),
            },
        };
        assert!(matches!(
            add_for(&valid_locator),
            Ok(AddTorrent::TorrentFileBytes(_))
        ));

        let bad_locator = Locator::Torrent {
            info_hash: None,
            source: TorrentSource::TorrentBytes {
                bytes_base64: "@@@not-base64@@@".to_owned(),
                filename: None,
            },
        };
        assert!(matches!(
            add_for(&bad_locator),
            Err(Failure::InvalidPath(_))
        ));
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn handle_queries_active_torrent_without_adding_and_writes_to_dynamic_root() {
        let seed_dir = tempfile::tempdir().unwrap();
        let boot_dir = tempfile::tempdir().unwrap();
        let dynamic_dir = tempfile::tempdir().unwrap();

        let data: Vec<u8> = (0..65_536).map(|i| (i * 13 % 251) as u8).collect();
        let seed_file = seed_dir.path().join("video.mkv");
        std::fs::write(&seed_file, &data).unwrap();

        let seeder_cancel = CancellationToken::new();
        let seeder = Session::new_with_opts(
            seed_dir.path().to_path_buf(),
            offline_options(Some("127.0.0.1:0".parse().unwrap())),
        )
        .await
        .unwrap();
        let seeder_addr = seeder.listen_addr().unwrap();

        // Create torrent pointing at our local HTTP tracker so Bt downloads via TCP.
        let probe_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let tracker_port = probe_listener.local_addr().unwrap().port();
        drop(probe_listener);
        let _ = tracker_port;

        // First create a torrent without trackers to get the HTTP server address,
        // or start the HTTP server after creating the torrent on a pre-bound listener.
        let http_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let http_addr = http_listener.local_addr().unwrap();

        let spawner = BlockingSpawner::new(2);
        let created = create_torrent(
            &seed_file,
            CreateTorrentOptions {
                name: Some("video.mkv"),
                trackers: vec![format!("http://{http_addr}/announce")],
                piece_length: Some(16 * 1024),
            },
            &spawner,
        )
        .await
        .unwrap();
        let hash_hex = created.info_hash().as_string();
        let torrent_bytes = created.as_bytes().unwrap().to_vec();

        let fetches = Arc::new(AtomicUsize::new(0));
        let fetches_bg = Arc::clone(&fetches);
        let torrent_for_http = torrent_bytes.clone();
        let http_task = tokio::spawn(async move {
            while let Ok((mut stream, _)) = http_listener.accept().await {
                let mut req = vec![0u8; 2048];
                let n = stream.read(&mut req).await.unwrap_or(0);
                let head = String::from_utf8_lossy(&req[..n]);
                let (ct, body) = if head.contains("GET /announce") {
                    let port = seeder_addr.port().to_be_bytes();
                    let mut b = b"d8:intervali60e5:peers6:".to_vec();
                    b.extend_from_slice(&[127, 0, 0, 1, port[0], port[1]]);
                    b.push(b'e');
                    ("text/plain", b)
                } else {
                    fetches_bg.fetch_add(1, Ordering::SeqCst);
                    ("application/x-bittorrent", torrent_for_http.clone())
                };
                let hdr = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: {ct}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(hdr.as_bytes()).await;
                let _ = stream.write_all(&body).await;
            }
        });

        seeder
            .add_torrent(
                AddTorrent::TorrentFileBytes(torrent_bytes.into()),
                Some(AddTorrentOptions {
                    overwrite: true,
                    disable_trackers: true,
                    ..AddTorrentOptions::default()
                }),
            )
            .await
            .unwrap();

        // Start Bt with boot_dir, then run a job targeting dynamic_dir!
        let bt_cancel = CancellationToken::new();
        let leecher_opts = SessionOptions {
            dht: None,
            listen: None,
            ..SessionOptions::default()
        };
        let bt = Bt::start_with_options(
            boot_dir.path().to_path_buf(),
            leecher_opts,
            bt_cancel.clone(),
        )
        .await
        .unwrap();

        let payload = JobPayload::Torrent(Locator::Torrent {
            info_hash: Some(InfoHash::parse(&hash_hex).unwrap()),
            source: TorrentSource::TorrentUrl {
                url: SensitiveUrl::new(format!("http://{http_addr}/video.torrent")),
            },
        });
        let dynamic_target = dynamic_dir.path().join("acq-dynamic");
        let dynamic_str = dynamic_target.display().to_string();

        // Before add_job, handle() MUST NOT call add_torrent (0 HTTP fetches).
        assert!(bt.handle(&payload, &dynamic_str).is_none());
        assert_eq!(fetches.load(Ordering::SeqCst), 0);

        let (id, handle) = bt.add_job(&payload, &dynamic_str).await.unwrap();
        assert_eq!(fetches.load(Ordering::SeqCst), 1);

        // Repeated sampling queries by ID and hash without re-fetching .torrent.
        for _ in 0..5 {
            let by_id = bt.handle_by_id(id).unwrap();
            let by_hash = bt.handle(&payload, &dynamic_str).unwrap();
            assert_eq!(by_id.id(), by_hash.id());
        }
        assert_eq!(fetches.load(Ordering::SeqCst), 1);

        tokio::time::timeout(
            std::time::Duration::from_secs(15),
            bt.wait_for(&handle, &bt_cancel),
        )
        .await
        .unwrap()
        .unwrap();

        let (done, total) = bt.progress_of(&handle);
        assert_eq!(done, data.len() as u64);
        assert_eq!(total, data.len() as u64);
        // Bytes landed in dynamic_dir, NOT boot_dir!
        assert_eq!(
            std::fs::read(dynamic_target.join("video.mkv")).unwrap(),
            data
        );
        assert!(!boot_dir.path().join("acq-dynamic").exists());

        bt_cancel.cancel();
        seeder_cancel.cancel();
        http_task.abort();
    }
}

/// Missing counters mean unknown verification, including zero-byte files during initialization.
fn file_snapshot(
    name: &str,
    index: usize,
    total: u64,
    verified: Option<u64>,
    selected: Option<&[usize]>,
) -> ClientFileSnapshot {
    let is_selected = selected.is_none_or(|indices| indices.contains(&index));
    ClientFileSnapshot {
        name: name.to_owned(),
        index: Some(index),
        total_bytes: Some(total),
        done_bytes: verified.unwrap_or(0).min(total),
        selected: is_selected,
        ready: is_selected && verified.is_some_and(|bytes| bytes >= total),
    }
}

#[cfg(test)]
mod file_snapshot_tests {
    use super::file_snapshot;
    #[test]
    fn multifile_verified_progress_is_independent() {
        let a = file_snapshot("Season/01.mkv", 0, 100, Some(100), Some(&[0, 1]));
        let b = file_snapshot("Season/02.mkv", 1, 200, Some(35), Some(&[0, 1]));
        let c = file_snapshot("extra.mkv", 2, 50, Some(50), Some(&[0, 1]));
        assert!(a.ready);
        assert_eq!(b.done_bytes, 35);
        assert!(!b.ready);
        assert!(!c.selected && !c.ready);
        assert!(!file_snapshot("empty", 3, 0, None, None).ready);
    }
}
