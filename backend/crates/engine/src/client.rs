//! The engine as a `DownloadClient`: submit, control, snapshot and events.

use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, PoisonError, Weak},
    time::{Duration, Instant},
};

use async_trait::async_trait;
use flasharr_core::{
    domain::{ids::ClientId, CoreError},
    ports::{
        ClientCommand, ClientEvent, ClientEventStream, ClientItem, ClientJob, ClientRef,
        DownloadClient, JobPayload,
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
    scheduler::{EntryState, Inner, StopReason},
    settings::DownloadSettings,
};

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

/// The internal HTTP download engine.
pub struct Engine {
    pub(crate) id: ClientId,
    pub(crate) run: Arc<RunContext>,
    pub(crate) me: Weak<Engine>,
    progress_interval: Duration,
    limiter: Arc<SpeedLimiter>,
    events: broadcast::Sender<ClientEvent>,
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

    /// Samples every running job once per interval and publishes progress that
    /// changed. One ticker serves every subscriber (bug B-RT-05).
    pub async fn run_ticker(self: Arc<Self>, cancel: CancellationToken) {
        let mut ticker = tokio::time::interval(self.progress_interval);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            tokio::select! {
                () = cancel.cancelled() => return,
                _ = ticker.tick() => self.tick(Instant::now()),
            }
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
            if let Some(progress) = entry.tracker.publish_if_changed(sampled) {
                changed.push(self.item_with(key, entry, progress));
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
        let job = {
            let mut inner = self.lock();
            let entry = inner.jobs.remove(key).ok_or_else(|| not_found(key))?;
            self.pump(&mut inner);
            entry.job
        };
        if matches!(job.payload, JobPayload::Torrent(_)) {
            if let Some(bt) = self.run.bt() {
                let folder = job.folder.display().to_string();
                bt.remove_job(&job.payload, &folder, delete_files).await;
            }
        }
        remove_files(&job, delete_files).await;
        self.emit(ClientEvent::Removed(self.reference(key)));
        Ok(())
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
/// paths inside the job's own folder are touched; the folder goes if empty.
async fn remove_files(job: &Job, delete_files: bool) {
    for file in &job.files {
        let _ = fs::remove_file(file.part_path()).await;
        let _ =
            crate::segment::record::remove(&crate::segment::record::record_path_for(&file.path))
                .await;
        if delete_files {
            let _ = fs::remove_file(&file.path).await;
        }
    }
    if delete_files
        && matches!(job.payload, JobPayload::Torrent(_))
        && job.folder.parent().is_some()
    {
        let _ = fs::remove_dir_all(&job.folder).await;
    } else {
        let _ = fs::remove_dir(&job.folder).await;
    }
}
