//! The engine as a `DownloadClient`: submit, control, snapshot and events.

use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, PoisonError, Weak},
    time::{Duration, Instant},
};

use async_trait::async_trait;
use flasharr_core::{
    domain::{
        ids::{AcquisitionId, ClientId},
        CoreError,
    },
    ports::{
        AcquisitionRepo, ClientCommand, ClientEvent, ClientEventStream, ClientItem, ClientJob,
        ClientRef, DownloadClient, JobPayload,
    },
};
use tokio::{fs, sync::broadcast};
use tokio_util::sync::CancellationToken;

use crate::{
    job::Job,
    limits::SpeedLimiter,
    progress::PROGRESS_INTERVAL,
    retry::{self, Action},
    runner::{ResolverLookup, RunContext},
    scheduler::{EntryState, Inner, SeedingEntry, StopReason},
    settings::DownloadSettings,
};

/// Live snapshot of an active post-completion seeding torrent (ADR 0020 P0.1).
#[derive(Debug, Clone, PartialEq)]
pub struct SeedingStatus {
    pub acquisition_id: String,
    pub uploaded_bytes: u64,
    pub total_bytes: u64,
    pub ratio: f64,
    pub elapsed_secs: u64,
    pub ratio_goal: f64,
    pub time_goal_minutes: u32,
}

/// The user agent of the legacy engine (`specs/acquisition.md` rule 19).
pub const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36";
/// Connect timeout and TCP keep-alive of the legacy engine (rule 19).
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(60);
pub const TCP_KEEPALIVE: Duration = Duration::from_secs(60);
/// Idle connections kept per host (rule 19).
pub const IDLE_PER_HOST: usize = 10;
/// A connection that sends no data for this long is abandoned and resumed
/// (new; the legacy engine had none, bug B-ACQ-13).
pub const IDLE_TIMEOUT: Duration = Duration::from_secs(60);
/// Events a slow subscriber may fall behind by before it misses some.
const EVENT_CAPACITY: usize = 1024;

/// Timings, overridable for tests.
#[derive(Debug, Clone)]
pub struct EngineConfig {
    pub idle_timeout: Duration,
    pub connect_timeout: Duration,
    pub progress_interval: Duration,
    /// Replaces every retry delay of the policy. `None` in production.
    pub retry_delay_override: Option<Duration>,
}

impl Default for EngineConfig {
    fn default() -> Self {
        Self {
            idle_timeout: IDLE_TIMEOUT,
            connect_timeout: CONNECT_TIMEOUT,
            progress_interval: PROGRESS_INTERVAL,
            retry_delay_override: None,
        }
    }
}

/// The internal HTTP & BitTorrent download engine.
pub struct Engine {
    pub(crate) id: ClientId,
    pub(crate) run: Arc<RunContext>,
    pub(crate) me: Weak<Engine>,
    progress_interval: Duration,
    limiter: Arc<SpeedLimiter>,
    events: broadcast::Sender<ClientEvent>,
    acquisitions: Mutex<Option<Arc<dyn AcquisitionRepo>>>,
    state: Mutex<Inner>,
}

impl Engine {
    /// An engine with the default `downloads` settings until
    /// [`Engine::apply_settings`] is called.
    pub fn new(
        id: ClientId,
        config: EngineConfig,
        resolvers: ResolverLookup,
    ) -> Result<Arc<Self>, CoreError> {
        let http = reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .connect_timeout(config.connect_timeout)
            .tcp_keepalive(TCP_KEEPALIVE)
            .pool_max_idle_per_host(IDLE_PER_HOST)
            .build()
            .map_err(|_| {
                CoreError::permanent("The download engine cannot start its HTTP client.")
            })?;
        let limiter = Arc::new(SpeedLimiter::default());
        let defaults = DownloadSettings::default();
        let (events, _) = broadcast::channel(EVENT_CAPACITY);
        Ok(Arc::new_cyclic(|me| Self {
            id,
            run: Arc::new(RunContext {
                http,
                idle_timeout: config.idle_timeout,
                delay_override: config.retry_delay_override,
                limiter: Arc::clone(&limiter),
                resolvers,
                workers: std::sync::Mutex::new(crate::segment::workers::Workers::from_settings(
                    &defaults,
                )),
                bt: std::sync::Mutex::new(None),
            }),
            me: me.clone(),
            progress_interval: config.progress_interval,
            limiter,
            events,
            acquisitions: Mutex::new(None),
            state: Mutex::new(Inner::new(
                PathBuf::from(defaults.download_root),
                defaults.max_concurrent as usize,
            )),
        }))
    }

    /// Applies new settings: the root for new jobs, the concurrency limit
    /// (pre-empting runs above a lower limit) and the speed limit.
    pub fn apply_settings(&self, settings: &DownloadSettings) {
        self.limiter.set_rate(
            settings
                .speed_limit_kib
                .map_or(0, |kib| u64::from(kib) * 1024),
        );
        let mut inner = self.lock();
        inner.root = PathBuf::from(settings.download_root.trim());
        inner.max_concurrent = (settings.max_concurrent as usize).max(1);
        inner.seed_ratio_limit = settings.seed_ratio_limit.max(0.0);
        inner.seed_time_minutes = settings.seed_time_minutes;
        inner.cleanup_staging_on_seed_stop = settings.cleanup_staging_on_seed_stop;
        *self
            .run
            .workers
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) =
            crate::segment::workers::Workers::from_settings(settings);
        self.pump(&mut inner);
    }

    /// Installs the BitTorrent engine handle (ADR-0018), once at startup.
    pub fn set_bt(&self) -> &std::sync::Mutex<Option<Arc<crate::bt::Bt>>> {
        &self.run.bt
    }

    /// Installs the [`AcquisitionRepo`] handle so post-seed cleanup verifies library placement.
    pub fn set_acquisitions(&self, repo: Arc<dyn AcquisitionRepo>) {
        *self
            .acquisitions
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(repo);
    }

    /// Snapshot of currently seeding completed BitTorrent jobs.
    pub fn seeding_snapshot(&self) -> Vec<SeedingStatus> {
        let Some(bt) = self.run.bt() else {
            return Vec::new();
        };
        let now = Instant::now();
        let inner = self.lock();
        let ratio_goal = inner.seed_ratio_limit;
        let time_goal_minutes = inner.seed_time_minutes;
        inner
            .seeding
            .iter()
            .map(|(acq_id, entry)| {
                let (uploaded_bytes, total_bytes) = bt.seed_stats_of(&entry.handle);
                let ratio = if total_bytes > 0 {
                    uploaded_bytes as f64 / total_bytes as f64
                } else {
                    0.0
                };
                SeedingStatus {
                    acquisition_id: acq_id.clone(),
                    uploaded_bytes,
                    total_bytes,
                    ratio,
                    elapsed_secs: now.saturating_duration_since(entry.started_at).as_secs(),
                    ratio_goal,
                    time_goal_minutes,
                }
            })
            .collect()
    }

    /// Samples every running job once per interval, reaps completed BitTorrent seeders
    /// whose ratio or duration goal is satisfied, and publishes progress changes.
    pub async fn run_ticker(self: Arc<Self>, cancel: CancellationToken) {
        let mut ticker = tokio::time::interval(self.progress_interval);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            tokio::select! {
                () = cancel.cancelled() => return,
                _ = ticker.tick() => {
                    let now = Instant::now();
                    self.tick(now);
                    self.reap_seeding(now).await;
                }
            }
        }
    }

    /// Stops and cleans up any seeding torrents that have reached their configured
    /// `seed_ratio_limit` or `seed_time_minutes` goal (ADR 0020 P0.1).
    pub async fn reap_seeding(&self, now: Instant) {
        let Some(bt) = self.run.bt() else {
            return;
        };
        let (finished, cleanup_staging, root) = {
            let mut inner = self.lock();
            let ratio_goal = inner.seed_ratio_limit;
            let time_goal = inner.seed_time_minutes;
            let cleanup = inner.cleanup_staging_on_seed_stop;
            let root = inner.root.clone();
            let completed_keys: Vec<String> = inner
                .seeding
                .iter()
                .filter_map(|(key, entry)| {
                    let (uploaded, total) = bt.seed_stats_of(&entry.handle);
                    let elapsed = now.saturating_duration_since(entry.started_at);
                    seeding_goal_met(uploaded, total, elapsed, ratio_goal, time_goal)
                        .then(|| key.clone())
                })
                .collect();
            let mut removed = Vec::with_capacity(completed_keys.len());
            for key in completed_keys {
                if let Some(entry) = inner.seeding.remove(&key) {
                    removed.push((key, entry));
                }
            }
            (removed, cleanup, root)
        };
        for (key, entry) in finished {
            self.finalize_torrent_cleanup(&bt, &key, &entry.job, &root, cleanup_staging)
                .await;
        }
    }

    /// One progress sample of every running job.
    pub fn tick(&self, now: Instant) {
        let mut inner = self.lock();
        let mut changed = Vec::new();
        for (key, entry) in &mut inner.jobs {
            if !matches!(entry.state, EntryState::Running(_)) {
                continue;
            }
            let sampled =
                entry
                    .tracker
                    .sample(now, entry.job.done_bytes(), entry.job.total_bytes());
            let progress_changed = entry.tracker.publish_if_changed(sampled).is_some();
            let item = self.item_with(key, entry, sampled);
            if progress_changed || item.files != entry.last_files {
                entry.last_files = item.files.clone();
                changed.push(item);
            }
        }
        drop(inner);
        for item in changed {
            self.emit(ClientEvent::Changed(item));
        }
    }

    pub(crate) fn lock(&self) -> MutexGuard<'_, Inner> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn emit(&self, event: ClientEvent) {
        // An error only means nobody is listening.
        let _ = self.events.send(event);
    }

    async fn remove(&self, key: &str, delete_files: bool) -> Result<(), CoreError> {
        // If this job was already promoted into post-completion seeding and a caller
        // now explicitly removes it (`delete_files = true`), stop seeding immediately.
        let (promoted_seeder, seeder_root) = {
            let mut inner = self.lock();
            let root = inner.root.clone();
            let seeder = if !inner.jobs.contains_key(key) {
                inner.seeding.remove(key)
            } else {
                None
            };
            (seeder, root)
        };
        if let Some(seeder) = promoted_seeder {
            if let Some(bt) = self.run.bt() {
                let folder = seeder.job.folder.display().to_string();
                bt.remove_job(&seeder.job.payload, &folder, delete_files)
                    .await;
            }
            remove_files(&seeder.job, &seeder_root, delete_files).await;
            return Ok(());
        }

        let handle = {
            let mut inner = self.lock();
            let entry = inner.jobs.get_mut(key).ok_or_else(|| not_found(key))?;
            match &mut entry.state {
                EntryState::Running(run) => {
                    run.stop = Some(StopReason::Remove);
                    run.cancel.cancel();
                    run.handle.take()
                }
                _ => None,
            }
        };
        // The transfer stops and closes its file before anything is removed
        // (bug B-ACQ-17).
        if let Some(handle) = handle {
            let _ = handle.await;
        }
        let (job, was_finished, root, seed_ratio_limit, seed_time_minutes, cleanup_staging) = {
            let mut inner = self.lock();
            let entry = inner.jobs.remove(key).ok_or_else(|| not_found(key))?;
            let finished = matches!(entry.state, EntryState::Finished);
            let root = inner.root.clone();
            let ratio = inner.seed_ratio_limit;
            let mins = inner.seed_time_minutes;
            let cleanup = inner.cleanup_staging_on_seed_stop;
            self.pump(&mut inner);
            (entry.job, finished, root, ratio, mins, cleanup)
        };
        if matches!(job.payload, JobPayload::Torrent(_)) {
            if let Some(bt) = self.run.bt() {
                let folder = job.folder.display().to_string();
                if delete_files {
                    bt.remove_job(&job.payload, &folder, true).await;
                    remove_files(&job, &root, true).await;
                } else if was_finished
                    && (seed_ratio_limit > 0.0 || seed_time_minutes > 0)
                    && bt.handle(&job.payload, &folder).is_some()
                {
                    if let Some(bt_handle) = bt.handle(&job.payload, &folder) {
                        self.lock().seeding.insert(
                            key.to_owned(),
                            SeedingEntry {
                                job: Arc::clone(&job),
                                handle: bt_handle,
                                started_at: Instant::now(),
                            },
                        );
                    }
                } else if was_finished {
                    self.finalize_torrent_cleanup(&bt, key, &job, &root, cleanup_staging)
                        .await;
                } else {
                    bt.remove_job(&job.payload, &folder, false).await;
                    remove_files(&job, &root, false).await;
                }
            } else {
                remove_files(&job, &root, delete_files).await;
            }
        } else {
            remove_files(&job, &root, delete_files).await;
        }
        self.emit(ClientEvent::Removed(self.reference(key)));
        Ok(())
    }

    async fn finalize_torrent_cleanup(
        &self,
        bt: &crate::bt::Bt,
        key: &str,
        job: &Job,
        root: &Path,
        cleanup_staging: bool,
    ) {
        let should_delete_staging = cleanup_staging && self.has_library_placement(key).await;
        let folder = job.folder.display().to_string();
        bt.remove_job(&job.payload, &folder, should_delete_staging)
            .await;
        remove_files(job, root, should_delete_staging).await;
    }

    async fn has_library_placement(&self, key: &str) -> bool {
        let repo = self
            .acquisitions
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        if let Some(repo) = repo {
            if let Ok(acq_id) = AcquisitionId::new(key) {
                if let Ok(Some(acq)) = repo.get(&acq_id).await {
                    return all_selected_files_imported(&acq.files, acq.state);
                }
            }
        }
        // No durable manifest means no proof that every sibling is safe.
        false
    }

    fn pause(&self, key: &str) -> Result<(), CoreError> {
        let mut inner = self.lock();
        let entry = inner.jobs.get_mut(key).ok_or_else(|| not_found(key))?;
        match &mut entry.state {
            EntryState::Queued => {
                entry.state = EntryState::Paused;
                let item = self.item(key, entry);
                self.emit(ClientEvent::Changed(item));
            }
            EntryState::Running(run) if run.stop.is_none() => {
                run.stop = Some(StopReason::Pause);
                run.cancel.cancel();
            }
            _ => {}
        }
        Ok(())
    }

    fn resume(&self, key: &str) -> Result<(), CoreError> {
        let mut inner = self.lock();
        let seq = inner.next_seq();
        let entry = inner.jobs.get_mut(key).ok_or_else(|| not_found(key))?;
        match &mut entry.state {
            EntryState::Paused | EntryState::Errored(_) => {
                entry.state = EntryState::Queued;
                entry.seq = seq;
                let item = self.item(key, entry);
                self.emit(ClientEvent::Changed(item));
                self.pump(&mut inner);
            }
            // A pause still on its way: send the run back to the queue instead.
            EntryState::Running(run) if run.stop == Some(StopReason::Pause) => {
                run.stop = Some(StopReason::Preempt);
            }
            _ => {}
        }
        Ok(())
    }
}

#[async_trait]
impl DownloadClient for Engine {
    fn id(&self) -> ClientId {
        self.id.clone()
    }

    fn accepts(&self, payload: &JobPayload) -> bool {
        matches!(payload, JobPayload::Links(_) | JobPayload::Torrent(_))
    }

    async fn submit(&self, job: &ClientJob) -> Result<ClientRef, CoreError> {
        let key = job.acquisition.as_str().to_owned();
        let mut inner = self.lock();
        let built = |root: &Path| {
            Job::from_client_job(job, root).map_err(|failure| match retry::action_for(&failure) {
                Action::Fail(error) => error,
                _ => CoreError::invalid(retry::describe(&failure)),
            })
        };
        let seq = inner.next_seq();
        let root = inner.root.clone();
        if let Some(entry) = inner.jobs.get_mut(&key) {
            // Submitting again returns the same job; a job that gave up starts
            // over with the new links.
            if matches!(entry.state, EntryState::Errored(_)) {
                entry.job = Arc::new(built(&root)?);
                entry.state = EntryState::Queued;
                entry.seq = seq;
                let item = self.item(&key, entry);
                self.emit(ClientEvent::Changed(item));
                self.pump(&mut inner);
            }
            return Ok(self.reference(&key));
        }
        inner.insert(key.clone(), built(&root)?);
        if let Some(entry) = inner.jobs.get_mut(&key) {
            let item = self.item(&key, entry);
            self.emit(ClientEvent::Changed(item));
        }
        self.pump(&mut inner);
        Ok(self.reference(&key))
    }

    async fn control(&self, item: &ClientRef, command: ClientCommand) -> Result<(), CoreError> {
        if item.client != self.id {
            return Err(not_found(&item.remote_id));
        }
        match command {
            ClientCommand::Pause => self.pause(&item.remote_id),
            ClientCommand::Resume => self.resume(&item.remote_id),
            ClientCommand::Remove { delete_files } => {
                self.remove(&item.remote_id, delete_files).await
            }
        }
    }

    async fn snapshot(&self) -> Result<Vec<ClientItem>, CoreError> {
        let mut inner = self.lock();
        let keys: Vec<String> = inner.jobs.keys().cloned().collect();
        Ok(keys
            .iter()
            .filter_map(|key| {
                let entry = inner.jobs.get_mut(key)?;
                Some(self.item(key, entry))
            })
            .collect())
    }

    fn events(&self) -> ClientEventStream {
        let receiver = self.events.subscribe();
        Box::pin(futures_util::stream::unfold(
            receiver,
            |mut receiver| async move {
                loop {
                    match receiver.recv().await {
                        Ok(event) => return Some((event, receiver)),
                        // A subscriber that fell behind misses events and should
                        // call `snapshot` (the port's contract).
                        Err(broadcast::error::RecvError::Lagged(_)) => continue,
                        Err(broadcast::error::RecvError::Closed) => return None,
                    }
                }
            },
        ))
    }
}

fn not_found(key: &str) -> CoreError {
    CoreError::not_found(format!("The download engine has no job for \"{key}\"."))
}

/// Removes the job's partial files, and its finished files when asked. Only
/// paths inside the job's own dedicated child folder under `root` are touched;
/// `root` itself is never passed to `remove_dir_all`.
async fn remove_files(job: &Job, root: &Path, delete_files: bool) {
    let is_dedicated_child =
        job.folder != root && job.folder.starts_with(root) && job.folder.parent().is_some();
    for file in &job.files {
        let _ = fs::remove_file(file.part_path()).await;
        let _ =
            crate::segment::record::remove(&crate::segment::record::record_path_for(&file.path))
                .await;
        if delete_files {
            let _ = fs::remove_file(&file.path).await;
        }
    }
    if delete_files && matches!(job.payload, JobPayload::Torrent(_)) && is_dedicated_child {
        let _ = fs::remove_dir_all(&job.folder).await;
    } else if is_dedicated_child {
        let _ = fs::remove_dir(&job.folder).await;
    }
}

fn seeding_goal_met(
    uploaded_bytes: u64,
    total_bytes: u64,
    elapsed: Duration,
    ratio_limit: f64,
    time_minutes: u32,
) -> bool {
    let ratio_enabled = ratio_limit > 0.0;
    let time_enabled = time_minutes > 0;
    let ratio_met = ratio_enabled
        && total_bytes > 0
        && (uploaded_bytes as f64 / total_bytes as f64) >= ratio_limit;
    let time_met =
        time_enabled && elapsed >= Duration::from_secs(u64::from(time_minutes).saturating_mul(60));
    match (ratio_enabled, time_enabled) {
        (false, false) => true,
        (true, false) => ratio_met,
        (false, true) => time_met,
        (true, true) => ratio_met || time_met,
    }
}

fn all_selected_files_imported(
    files: &[flasharr_core::domain::acquisition::AcquisitionFile],
    state: flasharr_core::domain::acquisition::AcquisitionState,
) -> bool {
    use flasharr_core::domain::acquisition::{AcquisitionFileState, AcquisitionState};
    let selected: Vec<_> = files
        .iter()
        .filter(|file| {
            file.tracking
                .as_ref()
                .is_none_or(|tracking| tracking.selected)
        })
        .collect();
    !selected.is_empty()
        && selected.iter().all(|file| {
            file.placed_path.is_some()
                && file
                    .tracking
                    .as_ref()
                    .map_or(state == AcquisitionState::Completed, |tracking| {
                        matches!(
                            tracking.state,
                            AcquisitionFileState::Imported | AcquisitionFileState::Skipped
                        )
                    })
        })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::*;

    #[test]
    fn seeding_goal_evaluates_ratio_and_time_boundaries() {
        // Immediate stop when both ratio and time are 0.
        assert!(seeding_goal_met(0, 1_000, Duration::ZERO, 0.0, 0));
        // Ratio-only goal.
        assert!(!seeding_goal_met(
            500,
            1_000,
            Duration::from_secs(3600),
            1.0,
            0
        ));
        assert!(seeding_goal_met(1_000, 1_000, Duration::ZERO, 1.0, 0));
        // Time-only goal.
        assert!(!seeding_goal_met(0, 1_000, Duration::from_secs(59), 0.0, 1));
        assert!(seeding_goal_met(0, 1_000, Duration::from_secs(60), 0.0, 1));
        // Combined OR goal: either threshold stops seeding.
        assert!(seeding_goal_met(
            1_000,
            1_000,
            Duration::from_secs(10),
            1.0,
            60
        ));
        assert!(seeding_goal_met(
            10,
            1_000,
            Duration::from_secs(3600),
            1.0,
            60
        ));
    }

    #[test]
    fn cleanup_requires_every_selected_file_imported() {
        use flasharr_core::domain::acquisition::{
            AcquisitionFile, AcquisitionFileState as F, AcquisitionFileTracking,
            AcquisitionState as A,
        };
        let file = |name: &str, state, selected| AcquisitionFile {
            name: name.to_owned(),
            size_bytes: Some(100),
            placed_path: Some(format!("/library/{name}")),
            tracking: Some(AcquisitionFileTracking {
                index: None,
                done_bytes: 100,
                selected,
                ready: true,
                state,
                error: None,
                ticket: None,
                import_started_at: None,
            }),
        };
        let mut files = vec![
            file("01.mkv", F::Imported, true),
            file("02.mkv", F::Downloaded, true),
        ];
        assert!(!all_selected_files_imported(&files, A::Downloading));
        files[1].tracking.as_mut().unwrap().state = F::Imported;
        assert!(all_selected_files_imported(&files, A::Downloading));
        files.push(file("extra.mkv", F::Pending, false));
        assert!(all_selected_files_imported(&files, A::Completed));
        assert!(!all_selected_files_imported(&[], A::Completed));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn torrent_cleanup_removes_nested_unlinked_extras_while_preserving_root_and_library() {
        use flasharr_core::domain::{
            locator::{Locator, SensitiveUrl, TorrentSource},
            InfoHash,
        };

        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("downloads");
        let acq_staging = root.join("acq-multi-1");
        let nested = acq_staging.join("Movie.2026.1080p").join("Sample");
        let library = dir.path().join("movies");
        std::fs::create_dir_all(&nested).unwrap();
        std::fs::create_dir_all(&library).unwrap();

        let video = acq_staging.join("Movie.2026.1080p").join("movie.mkv");
        let nfo = acq_staging.join("Movie.2026.1080p").join("release.nfo");
        let sample = nested.join("sample.mkv");
        std::fs::write(&video, b"main-feature-bytes").unwrap();
        std::fs::write(&nfo, b"nfo-sidecar-nlink-1").unwrap();
        std::fs::write(&sample, b"sample-nlink-1").unwrap();

        // Hardlink only the main feature into `/movies` (leaving `.nfo` and `Sample/` at nlink == 1).
        let placed = library.join("Movie (2026).mkv");
        std::fs::hard_link(&video, &placed).unwrap();

        let locator = Locator::Torrent {
            info_hash: Some(InfoHash::parse("0123456789abcdef0123456789abcdef01234567").unwrap()),
            source: TorrentSource::Magnet {
                uri: SensitiveUrl::new(
                    "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567",
                ),
            },
        };
        let job = Job::from_client_job(
            &ClientJob {
                acquisition: AcquisitionId::new("acq-multi-1").unwrap(),
                payload: JobPayload::Torrent(locator.clone()),
                folder: "acq-multi-1".to_owned(),
                label: "flasharr".to_owned(),
                resolver: None,
                target: None,
            },
            &root,
        )
        .unwrap();
        remove_files(&job, &root, true).await;
        // Entire `<download_root>/acq-multi-1` staging tree (including unlinked .nfo/sample) is gone:
        assert!(!acq_staging.exists());
        // `download_root` itself and placed library hardlink remain intact:
        assert!(root.exists());
        assert_eq!(std::fs::read(&placed).unwrap(), b"main-feature-bytes");

        // Guard: an empty `ClientJob.folder` resolving to `root` itself must NEVER wipe `root`.
        let other = root.join("other-active-download.part");
        std::fs::write(&other, b"in-flight").unwrap();
        let root_job = Job::from_client_job(
            &ClientJob {
                acquisition: AcquisitionId::new("acq-empty-folder").unwrap(),
                payload: JobPayload::Torrent(locator),
                folder: String::new(),
                label: "flasharr".to_owned(),
                resolver: None,
                target: None,
            },
            &root,
        )
        .unwrap();
        remove_files(&root_job, &root, true).await;
        assert!(root.exists());
        assert!(other.exists());
    }
}
