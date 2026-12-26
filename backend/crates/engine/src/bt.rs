//! The native BitTorrent executor (M11 T-B2, ADR-0018).
//!
//! One embedded librqbit `Session` per process serves every torrent job:
//! resolve (metadata) → download into the engine's download-root staging
//! folder → placement reuses the engine's existing Placing/Importing steps.
//! rqbit's own piece storage is the resume data; the engine persists only
//! what the acquisition store already holds (progress), never piece state.

use std::{
    collections::HashSet,
    net::Ipv4Addr,
    path::{Component, Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use flasharr_core::{
    domain::{
        locator::{decode_base64_bounded, Locator, TorrentSource, MAX_TORRENT_BYTES},
        media::Target,
    },
    ports::{ClientFileSnapshot, JobPayload},
};
use librqbit::{
    api::TorrentIdOrHash, AddTorrent, AddTorrentOptions, AddTorrentResponse, Api,
    ConnectionOptions, DhtSessionConfig, ListenerMode, ListenerOptions, Magnet, ManagedTorrent,
    PeerConnectionOptions, Session, SessionOptions, TorrentStatsState,
};
use tokio_util::sync::CancellationToken;

use crate::retry::Failure;

/// Default timeout for resolving torrent/magnet metadata before failing the
/// attempt and freeing its concurrency slot.
pub const DEFAULT_METADATA_TIMEOUT: Duration = Duration::from_secs(90);

/// Public tracker URLs appended only to non-private torrents and public
/// magnets so trackerless magnets can discover peers inside NAT/VPN
/// environments without ever leaking private torrents to public trackers.
pub(crate) const DEFAULT_PUBLIC_TRACKER_URLS: &[&str] = &[
    "udp://tracker.opentrackr.org:1337/announce",
    "udp://open.stealth.si:80/announce",
    "udp://open.demonii.com:1337/announce",
    "udp://tracker.torrent.eu.org:451/announce",
    "udp://exodus.desync.com:6969/announce",
    "udp://tracker.openbittorrent.com:6969/announce",
    "udp://tracker.bittor.pw:1337/announce",
    "http://tracker.opentrackr.org:1337/announce",
    "http://tracker.gbitt.info:80/announce",
    "https://tracker.tamersunion.org:443/announce",
];

#[cfg(test)]
pub(crate) fn default_public_trackers() -> HashSet<reqwest::Url> {
    DEFAULT_PUBLIC_TRACKER_URLS
        .iter()
        .filter_map(|raw| reqwest::Url::parse(raw).ok())
        .collect()
}

pub(crate) fn default_public_tracker_strings() -> Vec<String> {
    DEFAULT_PUBLIC_TRACKER_URLS
        .iter()
        .map(|raw| (*raw).to_owned())
        .collect()
}

fn is_private_torrent_bytes(bytes: &[u8]) -> bool {
    // Fail closed: if the `.torrent` bytes cannot be parsed, do not inject public trackers.
    librqbit::torrent_from_bytes(bytes)
        .map(|parsed| parsed.info.data.private)
        .unwrap_or(true)
}

fn magnet_looks_private(uri: &str) -> bool {
    let lower = uri.to_ascii_lowercase();
    let needles = ["passkey=", "authkey=", "torrent_pass=", "token=", "key="];
    if needles.iter().any(|needle| lower.contains(needle)) {
        return true;
    }
    if let Ok(parsed) = reqwest::Url::parse(uri) {
        return parsed.query_pairs().any(|(_, value)| {
            let decoded = value.to_ascii_lowercase();
            needles.iter().any(|needle| decoded.contains(needle))
        });
    }
    false
}

/// Appends [`DEFAULT_PUBLIC_TRACKER_URLS`] to public magnet URIs while leaving
/// magnets carrying private-tracker credentials untouched.
pub(crate) fn augment_public_magnet(uri: &str) -> String {
    if magnet_looks_private(uri) {
        return uri.to_owned();
    }
    let Ok(mut parsed) = reqwest::Url::parse(uri) else {
        return uri.to_owned();
    };
    if parsed.scheme() != "magnet" {
        return uri.to_owned();
    }
    let existing: HashSet<String> = parsed
        .query_pairs()
        .filter(|(k, _)| k.eq_ignore_ascii_case("tr"))
        .map(|(_, v)| v.into_owned())
        .collect();
    {
        let mut pairs = parsed.query_pairs_mut();
        for tracker in DEFAULT_PUBLIC_TRACKER_URLS {
            if !existing.contains(*tracker) {
                pairs.append_pair("tr", tracker);
            }
        }
    }
    parsed.to_string()
}

/// Returns extra public trackers ONLY for decoded non-private `.torrent` bytes.
/// Private `.torrent` files and `TorrentUrl` locators (which may point to a
/// private indexer) never receive injected public trackers.
pub(crate) fn extra_trackers_for(locator: &Locator) -> Option<Vec<String>> {
    let Locator::Torrent {
        source: TorrentSource::TorrentBytes { bytes_base64, .. },
        ..
    } = locator
    else {
        return None;
    };
    let bytes = decode_base64_bounded(bytes_base64, MAX_TORRENT_BYTES).ok()?;
    (!is_private_torrent_bytes(&bytes)).then(default_public_tracker_strings)
}

/// Tightly bounded `librqbit-utp` socket options for WireGuard VPN (`tun0` MTU 1420)
/// inside a memory-constrained LXC container:
/// - `max_live_vsocks`: `32` (default `128`)
/// - `vsock_rx_bufsize_bytes`: `256 KiB` (default `1 MiB`)
/// - `vsock_tx_bufsize_bytes_initial`: `32 KiB`, `vsock_tx_bufsize_bytes_max`: `128 KiB` (default `1 MiB`)
/// - `link_mtu`: `1400` (fits inside WireGuard `tun0` MTU `1420`), `mtu_probe_max_retransmissions`: `0`
pub(crate) fn bounded_utp_socket_opts() -> librqbit_utp::SocketOpts {
    use std::num::NonZeroUsize;
    librqbit_utp::SocketOpts {
        link_mtu: NonZeroUsize::new(1400),
        vsock_rx_bufsize_bytes: NonZeroUsize::new(256 * 1024),
        vsock_tx_bufsize_bytes_initial: NonZeroUsize::new(32 * 1024),
        vsock_tx_bufsize_bytes_max: NonZeroUsize::new(128 * 1024),
        max_live_vsocks: NonZeroUsize::new(32),
        disable_nagle: true,
        mtu_probe_max_retransmissions: Some(0),
        remote_inactivity_timeout: Some(Duration::from_secs(15)),
        ..librqbit_utp::SocketOpts::default()
    }
}

/// Production `librqbit` session options tuned for NAT/VPN (Gluetun) inside a
/// memory-constrained LXC container:
/// - `TcpAndUtp` with tightly bounded `utp_opts` (`32` vsocks, `256 KiB` RX, `128 KiB` TX,
///   `link_mtu: 1400`) caps aggregate uTP buffers to ~12 MiB.
/// - `trackers` is intentionally **empty** at session level to avoid `librqbit 9.1.0`'s
///   bug (`session.rs:1571`) where single-tracker `private=1` torrents receive session trackers.
/// - `peer_limit: Some(60)` and `max_request_window: Some(256)` cap concurrent ring buffers
///   while covering high-RTT VPN BDP pipelines.
/// - `disable_local_service_discovery: true` avoids multicast `:6771` noise inside Docker/VPN.
pub(crate) fn production_session_options_for_port(listen_port: Option<u16>) -> SessionOptions {
    SessionOptions {
        ipv4_only: true,
        fastresume: true,
        peer_limit: Some(60),
        runtime_worker_threads: Some(8),
        disable_local_service_discovery: true,
        dht: Some(DhtSessionConfig {
            persistence: None,
            ..DhtSessionConfig::default()
        }),
        listen: Some(ListenerOptions {
            mode: ListenerMode::TcpAndUtp,
            listen_addr: (Ipv4Addr::UNSPECIFIED, listen_port.unwrap_or(0)).into(),
            announce_port: listen_port,
            enable_upnp_port_forwarding: false,
            utp_opts: Some(bounded_utp_socket_opts()),
            ipv4_only: true,
            ..ListenerOptions::default()
        }),
        connect: Some(ConnectionOptions {
            enable_tcp: true,
            proxy_url: None,
            peer_opts: Some(PeerConnectionOptions {
                connect_timeout: Some(Duration::from_secs(5)),
                read_write_timeout: Some(Duration::from_secs(20)),
                keep_alive_interval: Some(Duration::from_secs(60)),
                max_request_window: Some(256),
            }),
        }),
        trackers: HashSet::new(),
        ..SessionOptions::default()
    }
}

#[cfg(test)]
pub(crate) fn production_session_options() -> SessionOptions {
    production_session_options_for_port(None)
}

/// Live snapshot of a single connected BitTorrent peer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TorrentPeerSnapshot {
    pub addr: String,
    pub state: String,
    pub conn_kind: Option<String>,
    pub client_name: Option<String>,
    pub incoming: bool,
    pub fetched_bytes: u64,
    pub uploaded_bytes: u64,
    pub errors: u32,
}

/// Live swarm, tracker, and piece telemetry for one managed torrent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TorrentInspectSnapshot {
    pub info_hash: String,
    pub state: String,
    pub is_private: bool,
    pub listen_port: Option<u16>,
    pub piece_length: u64,
    pub total_pieces: u32,
    pub downloaded_pieces: u64,
    pub downloaded_bytes: u64,
    pub uploaded_bytes: u64,
    pub total_bytes: u64,
    pub download_speed_bps: u64,
    pub upload_speed_bps: u64,
    pub peers_live: u32,
    pub peers_seeders: u32,
    pub peers_connecting: u32,
    pub peers_queued: u32,
    pub peers_dead: u32,
    pub peers_seen: u32,
    pub peers_live_tcp: u32,
    pub peers_live_utp: u32,
    pub trackers: Vec<String>,
    pub peers: Vec<TorrentPeerSnapshot>,
}

/// Redacts a tracker URL so private passkeys, tokens, and userinfo are never exposed.
pub fn redact_tracker_url(url: &reqwest::Url) -> String {
    let mut cleaned = url.clone();
    cleaned.set_query(None);
    cleaned.set_fragment(None);
    let _ = cleaned.set_username("");
    let _ = cleaned.set_password(None);
    cleaned.to_string()
}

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
    metadata_timeout: Duration,
    reannounce_notify: Arc<tokio::sync::Notify>,
}

impl Bt {
    /// Starts the session with an ephemeral IPv4 listen port.
    pub async fn start(download_root: PathBuf, cancel: CancellationToken) -> Result<Self, Failure> {
        Self::start_with_listen_port(download_root, None, cancel).await
    }

    /// Starts the session bound to `listen_port` when provided (for VPN/router
    /// port forwarding). If binding the configured port fails, logs a warning
    /// and falls back to an ephemeral port so downloads remain available.
    pub async fn start_with_listen_port(
        download_root: PathBuf,
        listen_port: Option<u16>,
        cancel: CancellationToken,
    ) -> Result<Self, Failure> {
        match Self::start_with_options(
            download_root.clone(),
            production_session_options_for_port(listen_port),
            cancel.clone(),
        )
        .await
        {
            Ok(bt) => Ok(bt),
            Err(err) if listen_port.is_some() => {
                tracing::warn!(
                    port = listen_port,
                    reason = ?err,
                    "failed to bind configured BitTorrent listen port; falling back to an ephemeral port"
                );
                Self::start_with_options(
                    download_root,
                    production_session_options_for_port(None),
                    cancel,
                )
                .await
            }
            Err(err) => Err(err),
        }
    }

    /// The bound TCP listener address for incoming peer connections, when enabled.
    pub fn listen_addr(&self) -> Option<std::net::SocketAddr> {
        self.session.listen_addr()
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
            metadata_timeout: DEFAULT_METADATA_TIMEOUT,
            reannounce_notify: Arc::new(tokio::sync::Notify::new()),
        })
    }

    /// Overrides the timeout used when resolving torrent/magnet metadata.
    #[must_use]
    pub fn with_metadata_timeout(mut self, timeout: Duration) -> Self {
        self.metadata_timeout = timeout;
        self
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
        self.add_job_for_selection(job_payload, folder, target, &[])
            .await
    }

    /// Adds a torrent job scoped to an optional media [`Target`] and optional
    /// explicit torrent-relative `selected_files` paths.
    pub async fn add_job_for_selection(
        &self,
        job_payload: &JobPayload,
        folder: &str,
        target: Option<&Target>,
        selected_files: &[String],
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
        if !selected_files.is_empty() {
            let indices = self
                .select_indices_from_manifest(locator, target, selected_files)
                .await?;
            return self
                .add_locator(locator, &output_folder, indices, None)
                .await;
        }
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
                let indices = self
                    .select_indices_from_manifest(locator, target, &[])
                    .await?;
                self.add_locator(locator, &output_folder, indices, None)
                    .await
            }
            Err(err) => Err(err),
        }
    }

    /// Waits until a managed torrent finishes downloading or either the
    /// session's shutdown token or the job's `cancel` token fires. Re-attaches
    /// cleanly when [`Self::reannounce`] momentarily pauses and restarts a live
    /// torrent so tracker re-announces never abort an active download.
    pub async fn wait_for(
        &self,
        handle: &ManagedTorrentHandle,
        cancel: &CancellationToken,
    ) -> Result<(), Failure> {
        loop {
            let reannounce = self.reannounce_notify.notified();
            tokio::select! {
                () = self.cancel.cancelled() => {
                    let _ = self.session.pause(handle).await;
                    return Err(Failure::Cancelled);
                }
                () = cancel.cancelled() => {
                    let _ = self.session.pause(handle).await;
                    return Err(Failure::Cancelled);
                }
                () = reannounce => {
                    if handle.stats().finished {
                        return Ok(());
                    }
                    continue;
                }
                checked = handle.wait_until_completed() => {
                    return checked.map_err(|error| {
                        tracing::warn!(%error, "the torrent failed");
                        Failure::BodyInterrupted
                    });
                }
            }
        }
    }

    /// Forces an immediate tracker re-announce and resets peer backoff for a
    /// live torrent without re-hashing files on disk.
    pub async fn reannounce(&self, handle: &ManagedTorrentHandle) -> Result<(), Failure> {
        if handle.live().is_none() {
            return Err(Failure::InvalidPath(
                "Torrent must be active (not initializing or paused) to re-announce.".to_owned(),
            ));
        }
        self.session.pause(handle).await.map_err(|error| {
            tracing::warn!(%error, "failed to pause torrent for re-announce");
            Failure::InvalidPath(format!("Could not pause torrent to re-announce: {error}"))
        })?;
        self.reannounce_notify.notify_waiters();
        self.session.unpause(handle).await.map_err(|error| {
            tracing::warn!(%error, "failed to restart torrent after re-announce");
            Failure::InvalidPath(format!("Could not restart torrent after re-announce: {error}"))
        })?;
        self.reannounce_notify.notify_waiters();
        Ok(())
    }

    /// Returns a live snapshot of peers, redacted trackers, piece progress, and
    /// swarm counters for a managed torrent.
    pub fn inspect(&self, handle: &ManagedTorrentHandle) -> TorrentInspectSnapshot {
        let stats = handle.stats();
        let (is_private, piece_length, total_pieces) = handle
            .with_metadata(|m| {
                let lengths = m.info.lengths();
                (
                    m.info.info().private,
                    u64::from(lengths.default_piece_length()),
                    lengths.total_pieces(),
                )
            })
            .unwrap_or((false, 0, 0));
        let mut trackers: Vec<String> = handle
            .shared()
            .trackers
            .iter()
            .map(redact_tracker_url)
            .collect();
        trackers.sort();
        trackers.dedup();
        let (download_speed_bps, upload_speed_bps, downloaded_pieces, ps, peers) =
            collect_live_swarm(&self.session, handle, &stats);
        TorrentInspectSnapshot {
            info_hash: handle.info_hash().as_string(),
            state: stats.state.to_string(),
            is_private,
            listen_port: self.session.listen_addr().map(|addr| addr.port()),
            piece_length,
            total_pieces,
            downloaded_pieces,
            downloaded_bytes: stats.progress_bytes,
            uploaded_bytes: stats.uploaded_bytes,
            total_bytes: stats.total_bytes,
            download_speed_bps,
            upload_speed_bps,
            peers_live: ps.live,
            peers_seeders: ps.live_seeders,
            peers_connecting: ps.connecting,
            peers_queued: ps.queued,
            peers_dead: ps.dead,
            peers_seen: ps.seen,
            peers_live_tcp: ps.live_tcp,
            peers_live_utp: ps.live_utp,
            trackers,
            peers,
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

    /// The torrent's display name from resolved metadata, when available.
    pub fn name_of(&self, handle: &ManagedTorrentHandle) -> Option<String> {
        let name = handle.name()?;
        let trimmed = name.trim();
        (!trimmed.is_empty()).then(|| trimmed.to_owned())
    }

    /// Live/paused verified progress and chunk-level download speed `(done, total, speed_bps)`.
    /// Returns `None` during `Initializing` (hash checking) or `Error` so `checked_bytes`
    /// is never mistaken for downloaded bytes or latched into the monotonic progress buffer.
    pub fn live_progress_of(&self, handle: &ManagedTorrentHandle) -> Option<(u64, u64, u64)> {
        let stats = handle.stats();
        match stats.state {
            TorrentStatsState::Live | TorrentStatsState::Paused => {
                let speed_bps = stats
                    .live
                    .as_ref()
                    .map_or(0, |live| live.download_speed.as_bytes());
                Some((stats.progress_bytes, stats.total_bytes, speed_bps))
            }
            TorrentStatsState::Initializing { .. } | TorrentStatsState::Error => None,
        }
    }

    /// Bytes on disk for this torrent, from rqbit's live/paused piece state.
    /// Returns `(0, total_bytes)` while `Initializing` (hash check) so checked bytes
    /// never pollute download progress.
    pub fn progress_of(&self, handle: &ManagedTorrentHandle) -> (u64, u64) {
        let stats = handle.stats();
        match stats.state {
            TorrentStatsState::Live | TorrentStatsState::Paused => {
                (stats.progress_bytes, stats.total_bytes)
            }
            TorrentStatsState::Initializing { .. } | TorrentStatsState::Error => {
                (0, stats.total_bytes)
            }
        }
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

    async fn select_indices_from_manifest(
        &self,
        locator: &Locator,
        target: Option<&Target>,
        selected_files: &[String],
    ) -> Result<Option<Vec<usize>>, Failure> {
        let add = add_for(locator)?;
        let opts = AddTorrentOptions {
            list_only: true,
            ..AddTorrentOptions::default()
        };
        let listed = tokio::time::timeout(
            self.metadata_timeout,
            self.session.add_torrent(add, Some(opts)),
        )
        .await
        .map_err(|_| {
            Failure::InvalidPath(format!(
                "Timed out resolving torrent metadata after {}s. No peers responded; retry or provide a .torrent file/tracker.",
                self.metadata_timeout.as_secs()
            ))
        })?
        .map_err(|error| add_error(&error))?;
        let AddTorrentResponse::ListOnly(listed) = listed else {
            return Ok(None);
        };
        let filenames: Vec<String> = listed
            .info
            .iter_file_details()
            .map(|fd| fd.filename.to_string())
            .collect();
        flasharr_core::domain::release::file_select::select_torrent_file_indices(
            &filenames,
            target,
            selected_files,
        )
        .map_err(Failure::InvalidPath)
    }

    async fn add_locator(
        &self,
        locator: &Locator,
        output_folder: &Path,
        only_files: Option<Vec<usize>>,
        only_files_regex: Option<String>,
    ) -> Result<(usize, ManagedTorrentHandle), Failure> {
        let extra_trackers = extra_trackers_for(locator);
        let add_fut = self.session.add_torrent(
            add_for(locator)?,
            Some(self.options(
                output_folder,
                only_files.clone(),
                only_files_regex.clone(),
                extra_trackers.clone(),
            )),
        );
        let response = tokio::time::timeout(self.metadata_timeout, add_fut)
            .await
            .map_err(|_| {
                tracing::warn!(
                    timeout_secs = self.metadata_timeout.as_secs(),
                    "timed out resolving torrent metadata"
                );
                Failure::InvalidPath(format!(
                    "Timed out resolving torrent metadata after {}s. No peers responded; retry or provide a .torrent file/tracker.",
                    self.metadata_timeout.as_secs()
                ))
            })?
            .map_err(|error| add_error(&error))?;
        match response {
            AddTorrentResponse::Added(id, handle) => Ok((id, handle)),
            AddTorrentResponse::AlreadyManaged(id, handle) => {
                if handle.output_folder() == output_folder {
                    if let Some(requested) = only_files {
                        let mut union: HashSet<usize> = handle
                            .only_files()
                            .unwrap_or_default()
                            .into_iter()
                            .collect();
                        union.extend(requested);
                        let _ = self.session.update_only_files(&handle, &union).await;
                    }
                    if handle.is_paused() {
                        let _ = self.session.unpause(&handle).await;
                    }
                    return Ok((id, handle));
                }
                // Do not kill a sibling acquisition that is actively downloading
                // the same info_hash into another staging folder. Back off and
                // retry once it finishes or pauses.
                if !handle.is_paused() && !handle.stats().finished {
                    return Err(Failure::Status {
                        code: 503,
                        retry_after: Some(Duration::from_secs(10)),
                    });
                }
                // Detach the stale entry (preserving any files on disk) so a
                // re-submitted torrent under a newly configured download_root
                // writes to the new target folder.
                let _ = self.session.delete(TorrentIdOrHash::Id(id), false).await;
                match self
                    .session
                    .add_torrent(
                        add_for(locator)?,
                        Some(self.options(
                            output_folder,
                            only_files,
                            only_files_regex,
                            extra_trackers,
                        )),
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
        trackers: Option<Vec<String>>,
    ) -> AddTorrentOptions {
        AddTorrentOptions {
            overwrite: true,
            output_folder: Some(output_folder.display().to_string()),
            only_files,
            only_files_regex,
            trackers,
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

/// Fallback selector delegating to `flasharr_core`'s unified selector.
#[cfg(test)]
pub(crate) fn season_pack_video_indices_from_names(
    names: &[String],
    target_season: u32,
) -> Vec<usize> {
    flasharr_core::domain::release::file_select::select_torrent_file_indices(
        names,
        Some(&Target::Season {
            season: target_season,
        }),
        &[],
    )
    .ok()
    .flatten()
    .unwrap_or_default()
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
        } => Ok(AddTorrent::Url(augment_public_magnet(uri.expose()).into())),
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
    fn redact_tracker_url_strips_passkey_and_credentials() {
        let http =
            reqwest::Url::parse("https://user:pw@nethd.org/announce.php?passkey=secret123#frag")
                .unwrap();
        assert_eq!(redact_tracker_url(&http), "https://nethd.org/announce.php");

        let udp = reqwest::Url::parse("udp://tracker.opentrackr.org:1337/announce?foo=bar").unwrap();
        assert_eq!(
            redact_tracker_url(&udp),
            "udp://tracker.opentrackr.org:1337/announce"
        );
    }

    #[test]
    fn default_public_trackers_are_valid_and_non_empty() {
        let trackers = default_public_trackers();
        assert!(trackers.len() >= 8);
        assert!(trackers
            .iter()
            .any(|url| url.as_str() == "udp://tracker.opentrackr.org:1337/announce"));
    }

    #[test]
    fn production_session_options_bounds_utp_and_vpn_peer_tuning() {
        use std::num::NonZeroUsize;
        let opts = production_session_options();
        assert!(opts.ipv4_only);
        assert!(opts.fastresume);
        assert_eq!(opts.peer_limit, Some(60));
        assert_eq!(opts.runtime_worker_threads, Some(8));
        assert!(opts.disable_local_service_discovery);
        assert!(opts.trackers.is_empty());
        let listen = opts.listen.expect("listen options");
        assert!(listen.mode.tcp_enabled());
        assert!(listen.mode.utp_enabled());
        assert!(listen.ipv4_only);
        assert_eq!(listen.listen_addr.port(), 0);
        assert_eq!(listen.announce_port, None);
        assert!(!listen.enable_upnp_port_forwarding);
        let utp = listen.utp_opts.expect("bounded utp options");
        assert_eq!(utp.max_live_vsocks, NonZeroUsize::new(32));
        assert_eq!(utp.vsock_rx_bufsize_bytes, NonZeroUsize::new(256 * 1024));
        assert_eq!(utp.vsock_tx_bufsize_bytes_max, NonZeroUsize::new(128 * 1024));
        assert_eq!(utp.link_mtu, NonZeroUsize::new(1400));
        assert!(utp.disable_nagle);
        assert_eq!(utp.mtu_probe_max_retransmissions, Some(0));
        let peer_opts = opts
            .connect
            .expect("connect options")
            .peer_opts
            .expect("peer options");
        assert_eq!(peer_opts.connect_timeout, Some(Duration::from_secs(5)));
        assert_eq!(peer_opts.read_write_timeout, Some(Duration::from_secs(20)));
        assert_eq!(peer_opts.max_request_window, Some(256));

        let fixed = production_session_options_for_port(Some(32721));
        let fixed_listen = fixed.listen.expect("fixed listen options");
        assert_eq!(fixed_listen.listen_addr.port(), 32721);
        assert_eq!(fixed_listen.announce_port, Some(32721));
    }

    #[test]
    fn augment_public_magnet_appends_trackers_only_for_public_magnets() {
        let public = "magnet:?xt=urn:btih:a0452fd10cee892cebcc49afe4e78252b4f6778f&dn=Sample+Movie";
        let augmented = augment_public_magnet(public);
        let parsed = Magnet::parse(&augmented).expect("valid augmented magnet");
        assert_eq!(
            parsed.as_id20().unwrap().as_string(),
            "a0452fd10cee892cebcc49afe4e78252b4f6778f"
        );
        assert_eq!(parsed.name.as_deref(), Some("Sample Movie"));
        assert!(parsed.trackers.len() >= DEFAULT_PUBLIC_TRACKER_URLS.len());

        let private = "magnet:?xt=urn:btih:a0452fd10cee892cebcc49afe4e78252b4f6778f&tr=https%3A%2F%2Fnethd.org%2Fannounce.php%3Fpasskey%3Dabc123";
        assert_eq!(augment_public_magnet(private), private);
    }

    fn encode_b64_for_test(input: &[u8]) -> String {
        const TABLE: &[u8; 64] =
            b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
        for chunk in input.chunks(3) {
            let b0 = u32::from(chunk[0]);
            let b1 = u32::from(chunk.get(1).copied().unwrap_or(0));
            let b2 = u32::from(chunk.get(2).copied().unwrap_or(0));
            let triple = (b0 << 16) | (b1 << 8) | b2;
            out.push(TABLE[((triple >> 18) & 0x3f) as usize] as char);
            out.push(TABLE[((triple >> 12) & 0x3f) as usize] as char);
            out.push(if chunk.len() > 1 {
                TABLE[((triple >> 6) & 0x3f) as usize] as char
            } else {
                '='
            });
            out.push(if chunk.len() > 2 {
                TABLE[(triple & 0x3f) as usize] as char
            } else {
                '='
            });
        }
        out
    }

    #[test]
    fn extra_trackers_for_never_injects_public_trackers_into_private_torrents() {
        let private_bencode = b"d8:announce23:https://nethd.org/a.php4:infod6:lengthi1e4:name1:a12:piece lengthi16384e6:pieces20:012345678901234567897:privatei1eee";
        let private_loc = Locator::Torrent {
            info_hash: None,
            source: TorrentSource::TorrentBytes {
                bytes_base64: encode_b64_for_test(private_bencode),
                filename: Some("private.torrent".to_owned()),
            },
        };
        assert!(extra_trackers_for(&private_loc).is_none());

        let public_bencode = b"d8:announce25:https://pub.example/a.php4:infod6:lengthi1e4:name1:a12:piece lengthi16384e6:pieces20:01234567890123456789ee";
        let public_loc = Locator::Torrent {
            info_hash: None,
            source: TorrentSource::TorrentBytes {
                bytes_base64: encode_b64_for_test(public_bencode),
                filename: Some("public.torrent".to_owned()),
            },
        };
        assert_eq!(
            extra_trackers_for(&public_loc).unwrap().len(),
            DEFAULT_PUBLIC_TRACKER_URLS.len()
        );

        let url_loc = Locator::Torrent {
            info_hash: None,
            source: TorrentSource::TorrentUrl {
                url: SensitiveUrl::new("https://private.example/download.torrent"),
            },
        };
        assert!(extra_trackers_for(&url_loc).is_none());
    }

    #[tokio::test]
    async fn start_with_listen_port_binds_requested_port_and_falls_back_when_busy() {
        let dir = tempfile::tempdir().unwrap();
        let probe = TcpListener::bind("0.0.0.0:0").await.unwrap();
        let free_port = probe.local_addr().unwrap().port();
        drop(probe);

        let cancel1 = CancellationToken::new();
        let bt1 = Bt::start_with_listen_port(
            dir.path().to_path_buf(),
            Some(free_port),
            cancel1.clone(),
        )
        .await
        .unwrap();
        assert_eq!(bt1.listen_addr().unwrap().port(), free_port);
        cancel1.cancel();

        let busy = TcpListener::bind("0.0.0.0:0").await.unwrap();
        let busy_port = busy.local_addr().unwrap().port();
        let cancel2 = CancellationToken::new();
        let bt2 = Bt::start_with_listen_port(
            dir.path().to_path_buf(),
            Some(busy_port),
            cancel2.clone(),
        )
        .await
        .unwrap();
        let fallback_port = bt2.listen_addr().unwrap().port();
        assert_ne!(fallback_port, 0);
        assert_ne!(fallback_port, busy_port);
        cancel2.cancel();
        drop(busy);
    }

    #[test]
    fn season_pack_fallback_selects_videos_without_season_prefix() {
        let names = vec![
            "E01.mkv".to_owned(),
            "EP02.mkv".to_owned(),
            "Tap 03.mp4".to_owned(),
            "04.mkv".to_owned(),
            "sample.mkv".to_owned(),
            "readme.nfo".to_owned(),
            "S02E01.mkv".to_owned(),
        ];
        assert_eq!(season_pack_video_indices_from_names(&names, 1), vec![0, 1, 2, 3]);
    }

    #[tokio::test]
    async fn metadata_timeout_fails_instead_of_hanging() {
        let dir = tempfile::tempdir().unwrap();
        let cancel = CancellationToken::new();
        let bt = Bt::start_with_options(
            dir.path().to_path_buf(),
            offline_options(None),
            cancel.clone(),
        )
        .await
        .unwrap()
        .with_metadata_timeout(Duration::from_millis(120));
        let payload = JobPayload::Torrent(Locator::Torrent {
            info_hash: InfoHash::parse("a0452fd10cee892cebcc49afe4e78252b4f6778f").ok(),
            source: TorrentSource::Magnet {
                uri: SensitiveUrl::new(
                    "magnet:?xt=urn:btih:a0452fd10cee892cebcc49afe4e78252b4f6778f",
                ),
            },
        });
        let Err(err) = bt.add_job(&payload, "acq-timeout").await else {
            panic!("expected metadata timeout error");
        };
        assert!(matches!(err, Failure::InvalidPath(ref msg) if msg.contains("Timed out")));
        cancel.cancel();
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

#[derive(Default)]
struct PeerCounts {
    live: u32,
    live_seeders: u32,
    connecting: u32,
    queued: u32,
    dead: u32,
    seen: u32,
    live_tcp: u32,
    live_utp: u32,
}

fn collect_live_swarm(
    session: &Arc<Session>,
    handle: &ManagedTorrentHandle,
    stats: &librqbit::TorrentStats,
) -> (u64, u64, u64, PeerCounts, Vec<TorrentPeerSnapshot>) {
    let Some(live_stats) = stats.live.as_ref() else {
        return (0, 0, 0, PeerCounts::default(), Vec::new());
    };
    let down_bps = live_stats.download_speed.as_bytes();
    let up_bps = live_stats.upload_speed.as_bytes();
    let ps = &live_stats.snapshot.peer_stats;
    let counts = PeerCounts {
        live: ps.live,
        live_seeders: ps.live_seeders,
        connecting: ps.connecting,
        queued: ps.queued,
        dead: ps.dead,
        seen: ps.seen,
        live_tcp: ps.live_tcp,
        live_utp: ps.live_utp,
    };
    let api = Api::new(Arc::clone(session), None);
    let mut peers: Vec<TorrentPeerSnapshot> = api
        .api_peer_stats(TorrentIdOrHash::Id(handle.id()), Default::default())
        .map(|snap| {
            snap.peers
                .into_iter()
                .map(|(addr, p)| TorrentPeerSnapshot {
                    addr,
                    state: p.state.to_owned(),
                    conn_kind: p.conn_kind.map(|k| k.to_string()),
                    client_name: p.client_name,
                    incoming: p.counters.incoming_connections > 0,
                    fetched_bytes: p.counters.fetched_bytes,
                    uploaded_bytes: p.counters.uploaded_bytes,
                    errors: p.counters.errors,
                })
                .collect()
        })
        .unwrap_or_default();
    peers.sort_by(|a, b| {
        b.fetched_bytes
            .cmp(&a.fetched_bytes)
            .then_with(|| a.addr.cmp(&b.addr))
    });
    peers.truncate(50);
    (
        down_bps,
        up_bps,
        live_stats.snapshot.downloaded_and_checked_pieces,
        counts,
        peers,
    )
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
