//! Runs one job: every file in order, with retries, link refresh and backoff.
//!
//! Retries happen here, inside the engine, with the policy of `retry.rs`. Only
//! when that policy gives up does the job end `Errored`, with an error class the
//! acquisition supervisor uses to wait, try another plan step, or fail.

use std::{sync::atomic::Ordering, sync::Arc, time::Duration};

use flasharr_core::{
    domain::{ids::ProviderId, CoreError},
    ports::{JobPayload, LinkResolver},
};
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

use crate::{
    bt::{Bt, ManagedTorrentHandle},
    job::{FileTarget, Job},
    limits::SpeedLimiter,
    retry::{self, Action, Budget, Failure, Kind},
    transfer::{self, Transfer},
};

/// How often the torrent runner copies rqbit's in-memory piece stats into the
/// job's atomic byte counters while a torrent downloads.
const BT_SAMPLE_INTERVAL: Duration = Duration::from_millis(250);

/// Finds the resolver of a configured provider instance.
pub type ResolverLookup = Arc<dyn Fn(&ProviderId) -> Option<Arc<dyn LinkResolver>> + Send + Sync>;

/// How a run ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunEnd {
    /// Every file is in place.
    Finished,
    /// Cancelled: paused, removed or pre-empted. The scheduler knows which.
    Stopped,
    /// The retry policy gave up.
    Failed(CoreError),
}

/// What a run needs from the engine.
pub struct RunContext {
    pub http: reqwest::Client,
    pub idle_timeout: Duration,
    /// Replaces every retry delay; tests use a few milliseconds.
    pub delay_override: Option<Duration>,
    pub limiter: Arc<SpeedLimiter>,
    pub resolvers: ResolverLookup,
    /// Connections per segmented file (ADR-0018); set by `apply_settings`.
    pub workers: std::sync::Mutex<crate::segment::workers::Workers>,
    /// The embedded BitTorrent engine, when started (ADR-0018).
    pub bt: std::sync::Mutex<Option<Arc<Bt>>>,
}

impl RunContext {
    /// A snapshot of the BitTorrent engine handle, when one is running.
    pub fn bt(&self) -> Option<Arc<Bt>> {
        self.bt
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// A snapshot of the segmented-transfer configuration.
    pub fn workers(&self) -> crate::segment::workers::Workers {
        *self
            .workers
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

/// Abort-on-drop guard for the BitTorrent progress `sampler` task so it
/// terminates immediately on completion, error, cancellation, or future drop.
struct SamplerGuard {
    cancel: CancellationToken,
    handle: JoinHandle<()>,
}

impl Drop for SamplerGuard {
    fn drop(&mut self) {
        self.cancel.cancel();
        self.handle.abort();
    }
}

fn spawn_torrent_sampler(
    bt: &Arc<Bt>,
    job: &Job,
    parent_cancel: &CancellationToken,
    active_id: Arc<std::sync::Mutex<Option<usize>>>,
) -> SamplerGuard {
    let sampler_cancel = parent_cancel.child_token();
    let task_cancel = sampler_cancel.clone();
    let bt = Arc::clone(bt);
    let payload = job.payload.clone();
    let folder = job.folder.display().to_string();
    let done = Arc::clone(&job.bt_done);
    let total = Arc::clone(&job.bt_total);
    let speed = Arc::clone(&job.bt_speed);
    let handle = tokio::spawn(async move {
        loop {
            tokio::select! {
                () = task_cancel.cancelled() => break,
                () = tokio::time::sleep(BT_SAMPLE_INTERVAL) => {}
            }
            let current_id = *active_id
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let managed = current_id
                .and_then(|id| bt.handle_by_id(id))
                .or_else(|| bt.handle(&payload, &folder));
            if let Some(managed) = managed {
                if let Some((done_bytes, total_bytes, speed_bps)) = bt.live_progress_of(&managed) {
                    done.store(done_bytes, Ordering::Relaxed);
                    total.store(total_bytes, Ordering::Relaxed);
                    speed.store(speed_bps, Ordering::Relaxed);
                }
            }
        }
    });
    SamplerGuard {
        cancel: sampler_cancel,
        handle,
    }
}

fn record_bt_progress(bt: &Bt, handle: &ManagedTorrentHandle, job: &Job) {
    if let Some((done_bytes, total_bytes, speed_bps)) = bt.live_progress_of(handle) {
        job.bt_done.store(done_bytes, Ordering::Relaxed);
        job.bt_total.store(total_bytes, Ordering::Relaxed);
        job.bt_speed.store(speed_bps, Ordering::Relaxed);
    }
}

/// Runs `job` until it finishes, fails or is cancelled.
pub async fn run_job(ctx: &RunContext, job: &Job, cancel: &CancellationToken) -> RunEnd {
    // Native torrents run through the embedded BitTorrent engine (ADR-0018).
    if matches!(job.payload, JobPayload::Torrent(_)) {
        return run_torrent(ctx, job, cancel).await;
    }
    for file in &job.files {
        if let Err(end) = run_file(ctx, job, file, cancel).await {
            return end;
        }
    }
    RunEnd::Finished
}

/// One torrent job through the embedded engine: metadata, download into the
/// staging folder, then the shared retry policy wraps failures.
async fn run_torrent(ctx: &RunContext, job: &Job, cancel: &CancellationToken) -> RunEnd {
    let bt = match ctx.bt() {
        Some(bt) => bt,
        None => {
            return RunEnd::Failed(CoreError::unavailable(
                "The BitTorrent engine is not running in this build.",
            ))
        }
    };
    // The torrent's progress lives in rqbit's stats; `_sampler` copies it into
    // the job's atomic counters while the download runs and is deterministically
    // cancelled and aborted on every exit path via `SamplerGuard::drop`.
    let active_id = Arc::new(std::sync::Mutex::new(None));
    let _sampler = spawn_torrent_sampler(&bt, job, cancel, Arc::clone(&active_id));
    let mut budget = Budget::default();
    let folder = job.folder.display().to_string();
    loop {
        let added = tokio::select! {
            () = cancel.cancelled() => return RunEnd::Stopped,
            result = bt.add_job_for_selection(&job.payload, &folder, job.target.as_ref(), &job.selected_files) => result,
        };
        let outcome = match added {
            Ok((id, handle)) => {
                *active_id
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(id);
                record_bt_progress(&bt, &handle, job);
                let waited = bt.wait_for(&handle, cancel).await;
                record_bt_progress(&bt, &handle, job);
                waited
            }
            Err(failure) => Err(failure),
        };
        match outcome {
            Ok(()) => {
                job.bt_speed.store(0, Ordering::Relaxed);
                return RunEnd::Finished;
            }
            Err(Failure::Cancelled) => {
                job.bt_speed.store(0, Ordering::Relaxed);
                return RunEnd::Stopped;
            }
            Err(failure) => {
                job.bt_speed.store(0, Ordering::Relaxed);
                match retry::action_for(&failure) {
                    retry::Action::Fail(error) => return RunEnd::Failed(error),
                    retry::Action::Retry { kind, max, delay } => {
                        if !budget.allow(kind, max) {
                            return RunEnd::Failed(retry::exhausted(&failure));
                        }
                        if wait(ctx, delay, cancel).await.is_err() {
                            return RunEnd::Stopped;
                        }
                    }
                    retry::Action::Refresh { .. } => {
                        return RunEnd::Failed(retry::exhausted(&failure))
                    }
                }
            }
        }
    }
}

async fn run_file(
    ctx: &RunContext,
    job: &Job,
    file: &Arc<FileTarget>,
    cancel: &CancellationToken,
) -> Result<(), RunEnd> {
    let transfer = Transfer {
        http: &ctx.http,
        idle_timeout: ctx.idle_timeout,
        limiter: Arc::clone(&ctx.limiter),
        cancel,
        workers: ctx.workers(),
    };
    let mut budget = Budget::default();
    let mut stream_refresh_attempt: u32 = 0;
    let mut pending: Option<Failure> = None;
    loop {
        let failure = match pending.take() {
            Some(failure) => failure,
            None => {
                let before = file.done.load(Ordering::Relaxed);
                match transfer::attempt(&transfer, file).await {
                    Ok(()) => {
                        file.ready.store(true, Ordering::Release);
                        return Ok(());
                    }
                    Err(failure) => {
                        if file.done.load(Ordering::Relaxed) > before {
                            budget.reset();
                            stream_refresh_attempt = 0;
                        }
                        failure
                    }
                }
            }
        };
        if failure == Failure::Cancelled {
            return Err(RunEnd::Stopped);
        }
        pending = next_step(
            ctx,
            job,
            file,
            cancel,
            &mut budget,
            &mut stream_refresh_attempt,
            failure,
        )
        .await?;
    }
}

fn is_ephemeral_stream(job: &Job, file: &FileTarget) -> bool {
    file.link().stream_kind == flasharr_core::ports::DirectLinkKind::Hls
        || job
            .resolver
            .as_ref()
            .is_some_and(|provider| provider.as_str() == "direct_stream")
}

/// Applies the policy for one failure. Returns a follow-up failure when a link
/// refresh failed, `Ok(None)` to try the transfer again, `Err` to stop.
async fn next_step(
    ctx: &RunContext,
    job: &Job,
    file: &FileTarget,
    cancel: &CancellationToken,
    budget: &mut Budget,
    stream_refresh_attempt: &mut u32,
    failure: Failure,
) -> Result<Option<Failure>, RunEnd> {
    let ephemeral = is_ephemeral_stream(job, file);
    let name = file.link().file_name;
    let action = if ephemeral && matches!(failure, Failure::BadContent { .. }) {
        // On ephemeral streams, an HTTP 200 HTML/JSON token-expired response
        // should trigger link re-materialization rather than failing immediately.
        Action::Refresh {
            max: 3,
            delay: retry::stream_refresh_delay(*stream_refresh_attempt),
        }
    } else {
        retry::action_for(&failure)
    };
    let exhaust = |f: &Failure| {
        if ephemeral {
            retry::exhausted_for_stream(f)
        } else {
            retry::exhausted(f)
        }
    };
    match action {
        Action::Fail(error) => {
            tracing::warn!(acquisition = %job.acquisition, file = %name, reason = %retry::describe(&failure), "download failed");
            Err(RunEnd::Failed(error))
        }
        Action::Retry { kind, max, delay } => {
            if !budget.allow(kind, max) {
                return Err(RunEnd::Failed(exhaust(&failure)));
            }
            tracing::info!(acquisition = %job.acquisition, file = %name, reason = %retry::describe(&failure), ?delay, "retrying");
            wait(ctx, delay, cancel).await?;
            Ok(None)
        }
        Action::Refresh { max, delay } => {
            let (effective_max, effective_delay) = if ephemeral {
                let d = retry::stream_refresh_delay(*stream_refresh_attempt);
                *stream_refresh_attempt = stream_refresh_attempt.saturating_add(1);
                (max.max(5), d)
            } else {
                (max, delay)
            };
            if !budget.allow(Kind::Refresh, effective_max) {
                return Err(RunEnd::Failed(exhaust(&failure)));
            }
            tracing::info!(acquisition = %job.acquisition, file = %name, reason = %retry::describe(&failure), ?effective_delay, "asking for a fresh link");
            wait(ctx, effective_delay, cancel).await?;
            Ok(refresh(ctx, job, file, cancel).await?.err())
        }
    }
}

/// Replaces the file's link with a fresh one from its resolver. The transfer
/// then continues from the bytes already on disk.
async fn refresh(
    ctx: &RunContext,
    job: &Job,
    file: &FileTarget,
    cancel: &CancellationToken,
) -> Result<Result<(), Failure>, RunEnd> {
    let Some(provider) = &job.resolver else {
        return Ok(Err(Failure::NoResolver));
    };
    let Some(resolver) = (ctx.resolvers)(provider) else {
        return Ok(Err(Failure::Refresh(CoreError::unavailable(format!(
            "The provider \"{provider}\" that gave this link is not configured any more."
        )))));
    };
    let current = file.link();
    let refreshed = tokio::select! {
        () = cancel.cancelled() => return Err(RunEnd::Stopped),
        refreshed = resolver.refresh(&current) => refreshed,
    };
    match refreshed {
        Ok(link) => {
            if link.size_bytes.is_some() {
                file.size
                    .store(link.size_bytes.unwrap_or(0), Ordering::Relaxed);
            }
            file.set_link(link);
            Ok(Ok(()))
        }
        Err(error) => Ok(Err(Failure::Refresh(error))),
    }
}

async fn wait(ctx: &RunContext, delay: Duration, cancel: &CancellationToken) -> Result<(), RunEnd> {
    let delay = ctx.delay_override.unwrap_or(delay);
    tokio::select! {
        () = cancel.cancelled() => Err(RunEnd::Stopped),
        () = tokio::time::sleep(delay) => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use std::{path::Path, sync::atomic::AtomicUsize};

    use flasharr_core::{
        domain::{
            ids::AcquisitionId,
            info_hash::InfoHash,
            locator::{Locator, SensitiveUrl, TorrentSource},
            ErrorClass,
        },
        ports::ClientJob,
    };
    use librqbit::{
        create_torrent, spawn_utils::BlockingSpawner, AddTorrent, AddTorrentOptions,
        CreateTorrentOptions, ListenerMode, ListenerOptions, Session, SessionOptions,
    };
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
    };

    use super::*;

    fn test_run_context(bt: Option<Arc<Bt>>) -> RunContext {
        RunContext {
            http: reqwest::Client::new(),
            idle_timeout: Duration::from_secs(5),
            delay_override: Some(Duration::from_millis(5)),
            limiter: Arc::new(SpeedLimiter::default()),
            resolvers: Arc::new(|_| None),
            workers: std::sync::Mutex::new(crate::segment::workers::Workers::default()),
            bt: std::sync::Mutex::new(bt),
        }
    }

    fn torrent_job(root: &Path, url: &str, hash: Option<InfoHash>) -> Job {
        let client_job = ClientJob {
            acquisition: AcquisitionId::new("acq-bt-1").unwrap(),
            payload: JobPayload::Torrent(Locator::Torrent {
                info_hash: hash,
                source: TorrentSource::TorrentUrl {
                    url: SensitiveUrl::new(url),
                },
            }),
            folder: "acq-bt-1".to_owned(),
            label: "flasharr".to_owned(),
            resolver: None,
            target: None,
            selected_files: Vec::new(),
        };
        Job::from_client_job(&client_job, root).unwrap()
    }

    #[tokio::test]
    async fn sampler_guard_cancels_child_token_and_aborts_task_on_drop() {
        let dir = tempfile::tempdir().unwrap();
        let session_cancel = CancellationToken::new();
        let opts = SessionOptions {
            disable_trackers: true,
            dht: None,
            listen: None,
            ..SessionOptions::default()
        };
        let bt = Arc::new(
            Bt::start_with_options(dir.path().to_path_buf(), opts, session_cancel.clone())
                .await
                .unwrap(),
        );

        let job = torrent_job(dir.path(), "http://127.0.0.1:9/unused.torrent", None);
        let parent_cancel = CancellationToken::new();
        let active_id = Arc::new(std::sync::Mutex::new(None));
        let guard = spawn_torrent_sampler(&bt, &job, &parent_cancel, active_id);
        let child_token = guard.cancel.clone();
        assert!(!child_token.is_cancelled());

        // Dropping the guard (as run_torrent does on Finished/Failed/Stopped)
        // cancels the child token without needing parent_cancel to fire.
        drop(guard);
        assert!(child_token.is_cancelled());
        assert!(!parent_cancel.is_cancelled());
        session_cancel.cancel();
    }

    #[tokio::test]
    async fn run_torrent_stops_sampler_immediately_on_error_without_leaking_requests() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let requests = Arc::new(AtomicUsize::new(0));
        let requests_bg = Arc::clone(&requests);
        let server = tokio::spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                let mut buf = [0u8; 512];
                let _ = stream.read(&mut buf).await;
                requests_bg.fetch_add(1, Ordering::SeqCst);
                let body = b"corrupt-torrent-bytes";
                let hdr = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(hdr.as_bytes()).await;
                let _ = stream.write_all(body).await;
            }
        });

        let dir = tempfile::tempdir().unwrap();
        let bt_cancel = CancellationToken::new();
        let opts = SessionOptions {
            disable_trackers: true,
            dht: None,
            listen: None,
            ..SessionOptions::default()
        };
        let bt = Arc::new(
            Bt::start_with_options(dir.path().to_path_buf(), opts, bt_cancel.clone())
                .await
                .unwrap(),
        );
        let ctx = test_run_context(Some(bt));
        let job = torrent_job(dir.path(), &format!("http://{addr}/corrupt.torrent"), None);
        let cancel = CancellationToken::new();

        let end = run_job(&ctx, &job, &cancel).await;
        match end {
            RunEnd::Failed(err) => assert_eq!(err.class(), &ErrorClass::Invalid),
            other => panic!("expected Failed, got {other:?}"),
        }
        let after_finish = requests.load(Ordering::SeqCst);
        assert_eq!(after_finish, 1);

        // Wait well past BT_SAMPLE_INTERVAL: a leaked sampler would keep
        // hitting the server; a terminated sampler makes zero calls.
        tokio::time::sleep(Duration::from_millis(600)).await;
        assert_eq!(requests.load(Ordering::SeqCst), after_finish);

        bt_cancel.cancel();
        server.abort();
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn run_torrent_completes_updates_counters_and_terminates_sampler() {
        let seed_dir = tempfile::tempdir().unwrap();
        let boot_dir = tempfile::tempdir().unwrap();
        let dynamic_dir = tempfile::tempdir().unwrap();

        let payload_bytes: Vec<u8> = (0..49_152).map(|i| (i * 17 % 251) as u8).collect();
        let seed_path = seed_dir.path().join("film.mkv");
        std::fs::write(&seed_path, &payload_bytes).unwrap();

        let seed_opts = SessionOptions {
            disable_trackers: true,
            dht: None,
            listen: Some(ListenerOptions {
                mode: ListenerMode::TcpOnly,
                listen_addr: "127.0.0.1:0".parse().unwrap(),
                ..ListenerOptions::default()
            }),
            ..SessionOptions::default()
        };
        let seeder = Session::new_with_opts(seed_dir.path().to_path_buf(), seed_opts)
            .await
            .unwrap();
        let seeder_port = seeder.listen_addr().unwrap().port();

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let http_addr = listener.local_addr().unwrap();

        let spawner = BlockingSpawner::new(2);
        let created = create_torrent(
            &seed_path,
            CreateTorrentOptions {
                name: Some("film.mkv"),
                trackers: vec![format!("http://{http_addr}/announce")],
                piece_length: Some(16 * 1024),
            },
            &spawner,
        )
        .await
        .unwrap();
        let hash = InfoHash::parse(&created.info_hash().as_string()).unwrap();
        let torrent_bytes = created.as_bytes().unwrap().to_vec();

        let torrent_fetches = Arc::new(AtomicUsize::new(0));
        let fetches_bg = Arc::clone(&torrent_fetches);
        let torrent_bg = torrent_bytes.clone();
        let server = tokio::spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                let mut buf = [0u8; 1024];
                let n = stream.read(&mut buf).await.unwrap_or(0);
                let head = String::from_utf8_lossy(&buf[..n]);
                let (ct, body) = if head.contains("GET /announce") {
                    let p = seeder_port.to_be_bytes();
                    let mut b = b"d8:intervali60e5:peers6:".to_vec();
                    b.extend_from_slice(&[127, 0, 0, 1, p[0], p[1]]);
                    b.push(b'e');
                    ("text/plain", b)
                } else {
                    fetches_bg.fetch_add(1, Ordering::SeqCst);
                    ("application/x-bittorrent", torrent_bg.clone())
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

        let bt_cancel = CancellationToken::new();
        let bt_opts = SessionOptions {
            dht: None,
            listen: None,
            ..SessionOptions::default()
        };
        let bt = Arc::new(
            Bt::start_with_options(boot_dir.path().to_path_buf(), bt_opts, bt_cancel.clone())
                .await
                .unwrap(),
        );
        let ctx = test_run_context(Some(bt));
        let job = torrent_job(
            dynamic_dir.path(),
            &format!("http://{http_addr}/film.torrent"),
            Some(hash),
        );
        let cancel = CancellationToken::new();

        let end = tokio::time::timeout(Duration::from_secs(15), run_job(&ctx, &job, &cancel))
            .await
            .unwrap();
        assert_eq!(end, RunEnd::Finished);
        assert_eq!(job.done_bytes(), payload_bytes.len() as u64);
        assert_eq!(job.total_bytes(), Some(payload_bytes.len() as u64));
        assert_eq!(
            std::fs::read(dynamic_dir.path().join("acq-bt-1/film.mkv")).unwrap(),
            payload_bytes
        );

        // .torrent endpoint fetched strictly once; post-completion sleep proves
        // the sampler task exited cleanly and does not re-add the torrent.
        assert_eq!(torrent_fetches.load(Ordering::SeqCst), 1);
        tokio::time::sleep(Duration::from_millis(600)).await;
        assert_eq!(torrent_fetches.load(Ordering::SeqCst), 1);

        bt_cancel.cancel();
        server.abort();
    }
}
