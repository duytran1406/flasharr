//! The acquisition supervisor: the one place that changes an acquisition's state.
//!
//! Every change follows the same order (ARCHITECTURE section 3): compute the next
//! state with `transition()`, write it with a compare-and-set on the stored state,
//! then perform the side effect, then publish the event. A crash between two of
//! these leaves a state that recovery knows how to continue from, because every
//! side effect is idempotent: resolving the same locator again continues the same
//! remote work, and submitting the same acquisition again returns the same job.
//!
//! The work is spread over several files, all `impl Supervisor`:
//! `advance.rs` (the next step of an acquisition), `reactions.rs` (failures and
//! clean-up), `client_events.rs` (what download clients report), `commands.rs`
//! (what users ask for) and `recovery.rs` (the start of the process).

use std::{
    collections::{HashMap, HashSet},
    future::Future,
    sync::{Arc, Mutex, PoisonError, Weak},
    time::Duration,
};

use futures_util::{
    stream::{FuturesUnordered, SelectAll},
    FutureExt, StreamExt,
};
use tokio::sync::mpsc;

use super::{
    failure::RetryPolicy, placement::PlacementStep, progress::ProgressBuffer, providers::Providers,
};
use crate::{
    app::{
        events::EventBus,
        import::{confirm::HookTx, service::ImportService},
    },
    domain::{
        acquisition::{transition, Acquisition, AcquisitionEvent, AcquisitionState},
        event::{DomainEvent, Progress, Topic},
        ids::{AcquisitionId, ClientId},
        time::Timestamp,
        CoreError,
    },
    ports::{AcquisitionRepo, ClientEventStream, Clock, SaveOutcome},
};

/// The ports the pipeline works with.
pub struct PipelineParts {
    pub repo: Arc<dyn AcquisitionRepo>,
    pub providers: Arc<dyn Providers>,
    pub placement: Arc<dyn PlacementStep>,
    pub bus: Arc<EventBus>,
    pub clock: Arc<dyn Clock>,
    /// Drives the `Importing` phase with Sonarr or Radarr. `None` when no library
    /// manager is configured, in which case placement completes the acquisition
    /// (spec `placement-import.md` rule 13).
    pub import: Option<Arc<ImportService>>,
}

/// Timings and labels. The defaults are for production; tests shorten them.
#[derive(Debug, Clone)]
pub struct PipelineConfig {
    pub retry: RetryPolicy,
    /// How often timers are checked and progress is considered for writing.
    pub tick: Duration,
    /// How old the stored progress of a download may get (B-ACQ-10).
    pub progress_flush: Duration,
    /// How often to look for download clients that appeared after start.
    pub client_rescan: Duration,
    /// The label given to jobs, shown in clients that have labels.
    pub label: String,
    /// Maximum simultaneous link-resolve calls across acquisitions.
    pub resolve_concurrency: usize,
    /// Maximum deterministic jitter added to retry/wait backoff delays.
    pub retry_jitter_max: Duration,
    /// Spacing between resubmissions of recovered unfinished downloads.
    pub recovery_stagger: Duration,
}

impl Default for PipelineConfig {
    fn default() -> Self {
        Self {
            retry: RetryPolicy::default(),
            tick: Duration::from_secs(1),
            progress_flush: Duration::from_secs(3),
            client_rescan: Duration::from_secs(10),
            label: "flasharr".to_owned(),
            resolve_concurrency: 2,
            retry_jitter_max: Duration::from_secs(15),
            recovery_stagger: Duration::from_millis(500),
        }
    }
}

/// The result of a conditional save.
pub(super) enum Applied {
    Saved(Box<Acquisition>),
    /// Someone else changed the state first; nothing was written.
    Lost {
        actual: AcquisitionState,
    },
}

/// Drives acquisitions through their states.
pub struct Supervisor {
    pub(super) repo: Arc<dyn AcquisitionRepo>,
    pub(super) providers: Arc<dyn Providers>,
    pub(super) placement: Arc<dyn PlacementStep>,
    pub(super) import: Option<Arc<ImportService>>,
    pub(super) file_locks: Mutex<HashMap<AcquisitionId, Arc<tokio::sync::Mutex<()>>>>,
    import_hooks: Mutex<HashMap<AcquisitionId, HookTx>>,
    import_shutdown: tokio::sync::watch::Sender<bool>,
    /// A weak self-reference, so an import running alongside the loop can wake the
    /// supervisor to clean up when it finishes.
    me: Weak<Supervisor>,
    bus: Arc<EventBus>,
    clock: Arc<dyn Clock>,
    pub(super) config: PipelineConfig,
    pub(super) resolve_semaphore: Arc<tokio::sync::Semaphore>,
    pub(super) progress: ProgressBuffer,
    timers: Mutex<HashMap<AcquisitionId, Timestamp>>,
    driving: Mutex<HashMap<AcquisitionId, bool>>,
    last_flush: Mutex<Timestamp>,
    wake_tx: mpsc::UnboundedSender<AcquisitionId>,
    wake_rx: Mutex<Option<mpsc::UnboundedReceiver<AcquisitionId>>>,
}

impl Supervisor {
    /// A supervisor that does nothing until [`Supervisor::run`] is started.
    pub fn new(parts: PipelineParts, config: PipelineConfig) -> Arc<Self> {
        let (wake_tx, wake_rx) = mpsc::unbounded_channel();
        let (import_shutdown, _) = tokio::sync::watch::channel(false);
        let now = parts.clock.now();
        Arc::new_cyclic(|me| Self {
            repo: parts.repo,
            providers: parts.providers,
            placement: parts.placement,
            import: parts.import,
            file_locks: Mutex::new(HashMap::new()),
            import_hooks: Mutex::new(HashMap::new()),
            import_shutdown,
            me: me.clone(),
            bus: parts.bus,
            clock: parts.clock,
            resolve_semaphore: Arc::new(tokio::sync::Semaphore::new(
                config.resolve_concurrency.max(1),
            )),
            config,
            progress: ProgressBuffer::default(),
            timers: Mutex::new(HashMap::new()),
            driving: Mutex::new(HashMap::new()),
            last_flush: Mutex::new(now),
            wake_tx,
            wake_rx: Mutex::new(Some(wake_rx)),
        })
    }

    /// Asks the run loop to look at an acquisition and do whatever it needs next.
    pub fn wake(&self, id: &AcquisitionId) {
        // An error only means the loop is not running (tests).
        let _ = self.wake_tx.send(id.clone());
    }

    /// Fires the import hook for one acquisition and wakes the supervisor to drive
    /// it through the import confirmation. The hook must exist (the acquisition
    /// must be in the `Importing` state for this to be called), otherwise it does
    /// nothing.
    pub fn fire_import_hook(&self, id: &AcquisitionId) {
        let hooks = lock(&self.import_hooks);
        if let Some(tx) = hooks.get(id) {
            // A monotonically increasing tick; the value is not read, only the change.
            tx.send_modify(|tick| *tick = tick.wrapping_add(1));
        }
        self.wake(id);
    }

    /// Tells every running import to check now rather than at its next timer.
    ///
    /// A library manager calls this when it has imported something; it cannot say
    /// which acquisition, so every pending import polls. Returns how many were
    /// signalled.
    pub fn confirm_pending_imports(&self) -> usize {
        let hooks = lock(&self.import_hooks);
        for tx in hooks.values() {
            tx.send_modify(|tick| *tick = tick.wrapping_add(1));
        }
        hooks.len()
    }

    pub(super) fn start_import(&self, id: AcquisitionId) {
        let Some(service) = &self.import else {
            tracing::warn!(acquisition = %id, "cannot import without a library manager");
            return;
        };
        let (hook_tx, hook_rx) = crate::app::import::confirm::hook_channel();
        {
            let mut hooks = lock(&self.import_hooks);
            if hooks.contains_key(&id) {
                return;
            }
            hooks.insert(id.clone(), hook_tx);
        }
        let service = Arc::clone(service);
        let mut shutdown = self.import_shutdown.subscribe();
        let me = self.me.clone();
        tokio::spawn(async move {
            let result = tokio::select! {
                result = service.run(&id, Some(hook_rx)) => Some(result),
                _ = shutdown.wait_for(|stopping| *stopping) => None,
            };
            if let Some(supervisor) = me.upgrade() {
                if let Some(Err(error)) = result {
                    tracing::warn!(acquisition = %id, %error, "import worker failed");
                }
                let _ = lock(&supervisor.import_hooks).remove(&id);
            }
        });
    }

    pub(super) fn now(&self) -> Timestamp {
        self.clock.now()
    }

    /// The time `delay` from now.
    pub(super) fn after(&self, delay: Duration) -> Timestamp {
        self.now()
            .plus_millis(i64::try_from(delay.as_millis()).unwrap_or(i64::MAX))
    }

    /// Deterministic per-acquisition jitter in `[0, retry_jitter_max]` so
    /// batches that fail together do not retry in lockstep.
    pub(super) fn jitter_for(&self, id: &AcquisitionId, salt: u32) -> Duration {
        let max_ms = u64::try_from(self.config.retry_jitter_max.as_millis()).unwrap_or(u64::MAX);
        if max_ms == 0 {
            return Duration::ZERO;
        }
        let mut hash = 0xcbf2_9ce4_8422_2325_u64;
        for byte in id.as_str().bytes() {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
        for byte in salt.to_le_bytes() {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
        Duration::from_millis(hash % (max_ms + 1))
    }

    /// The stored acquisition, or `NotFound`.
    pub(super) async fn load(&self, id: &AcquisitionId) -> Result<Acquisition, CoreError> {
        self.repo
            .get(id)
            .await?
            .ok_or_else(|| CoreError::not_found("There is no such download."))
    }

    /// Moves an acquisition to the state `event` leads to, applying `edit` to the
    /// copy that is saved. The save is a compare-and-set on `current.state`.
    pub(super) async fn apply(
        &self,
        current: &Acquisition,
        event: AcquisitionEvent,
        edit: impl FnOnce(&mut Acquisition),
    ) -> Result<Applied, CoreError> {
        let to = transition(current.state, event)?;
        self.save(current, to, edit).await
    }

    /// Changes an acquisition without changing its state.
    pub(super) async fn save_same_state(
        &self,
        current: &Acquisition,
        edit: impl FnOnce(&mut Acquisition),
    ) -> Result<Applied, CoreError> {
        self.save(current, current.state, edit).await
    }

    async fn save(
        &self,
        current: &Acquisition,
        to: AcquisitionState,
        edit: impl FnOnce(&mut Acquisition),
    ) -> Result<Applied, CoreError> {
        let mut next = current.clone();
        next.state = to;
        next.updated_at = self.now();
        if let Some(progress) = self.progress.latest(&next.id) {
            next.progress = Some(progress);
        }
        edit(&mut next);
        match self.repo.save_if_state(&next, current.state).await? {
            SaveOutcome::Saved => {
                if to == AcquisitionState::Failed && current.state != to {
                    if let Some(error) = &next.error {
                        tracing::error!(
                            acquisition = %next.id, class = ?error.class(), %error,
                            "acquisition failed"
                        );
                    }
                }
                self.progress.mark_saved(&next.id);
                self.after_save(&next);
                Ok(Applied::Saved(Box::new(next)))
            }
            SaveOutcome::StateChanged { actual } => Ok(Applied::Lost { actual }),
        }
    }

    fn after_save(&self, saved: &Acquisition) {
        self.publish_changed(saved);
        if saved.state.is_finished() {
            self.progress.forget(&saved.id);
            self.cancel_timer(&saved.id);
        }
    }

    /// Publishes the state and progress of an acquisition.
    pub(super) fn publish_changed(&self, acquisition: &Acquisition) {
        self.publish_progress(acquisition, acquisition.progress);
    }

    pub(super) fn publish_progress(&self, acquisition: &Acquisition, progress: Option<Progress>) {
        self.bus.publish(
            Topic::Acquisition,
            DomainEvent::AcquisitionChanged {
                id: acquisition.id.clone(),
                files: acquisition.files.clone(),
                state: acquisition.state,
                progress,
                step_index: acquisition.plan.current_index(),
                step_total: acquisition.plan.steps().len(),
                fallback_reason: acquisition.plan.fallback_reason().map(str::to_owned),
            },
        );
    }

    pub(super) fn publish_removed(&self, id: &AcquisitionId) {
        self.bus.publish(
            Topic::Acquisition,
            DomainEvent::AcquisitionRemoved { id: id.clone() },
        );
    }

    pub(super) fn publish_provider_unhealthy(&self, instance: &str, message: &str) {
        self.bus.publish(
            Topic::Provider,
            DomainEvent::ProviderStatusChanged {
                instance: instance.to_owned(),
                healthy: false,
                message: message.to_owned(),
            },
        );
    }

    // ---- timers -----------------------------------------------------------

    /// Looks at the acquisition again at `at`.
    pub(super) fn schedule(&self, id: &AcquisitionId, at: Timestamp) {
        lock(&self.timers).insert(id.clone(), at);
    }

    pub(super) fn cancel_timer(&self, id: &AcquisitionId) {
        lock(&self.timers).remove(id);
    }

    fn take_due(&self, now: Timestamp) -> Vec<AcquisitionId> {
        let mut timers = lock(&self.timers);
        let due: Vec<AcquisitionId> = timers
            .iter()
            .filter(|(_, at)| **at <= now)
            .map(|(id, _)| id.clone())
            .collect();
        for id in &due {
            timers.remove(id);
        }
        due
    }

    // ---- one driver per acquisition ----------------------------------------

    /// Claims an acquisition for [`Supervisor::advance`]. When it is already
    /// being driven, asks that driver to look once more and returns `false`.
    pub(super) fn begin_drive(&self, id: &AcquisitionId) -> bool {
        let mut driving = lock(&self.driving);
        match driving.get_mut(id) {
            Some(again) => {
                *again = true;
                false
            }
            None => {
                driving.insert(id.clone(), false);
                true
            }
        }
    }

    /// Releases the claim. Returns `true` when someone asked for another look
    /// in the meantime, in which case the claim is kept.
    pub(super) fn finish_drive(&self, id: &AcquisitionId) -> bool {
        let mut driving = lock(&self.driving);
        match driving.get_mut(id) {
            Some(again) if *again => {
                *again = false;
                true
            }
            _ => {
                driving.remove(id);
                false
            }
        }
    }

    // ---- the clock-driven part ----------------------------------------------

    /// One pass of the timers: acquisitions whose wait is over are looked at
    /// again, and progress that is old enough is written to the store.
    pub async fn tick(&self) -> Result<(), CoreError> {
        let now = self.now();
        for id in self.take_due(now) {
            if let Err(error) = self.timer_due(&id).await {
                tracing::warn!(acquisition = %id, %error, "could not resume a waiting download");
            }
        }
        self.flush_progress(now).await;
        Ok(())
    }

    async fn flush_progress(&self, now: Timestamp) {
        let flush_ms = i64::try_from(self.config.progress_flush.as_millis()).unwrap_or(i64::MAX);
        {
            let mut last = lock(&self.last_flush);
            if now.millis().saturating_sub(last.millis()) < flush_ms {
                return;
            }
            *last = now;
        }
        for (id, progress) in self.progress.take_dirty() {
            match self.repo.record_progress(&id, progress).await {
                Ok(()) => {}
                // The acquisition was removed while bytes were still moving.
                Err(error) if error.class() == &crate::domain::ErrorClass::NotFound => {
                    self.progress.forget(&id);
                }
                Err(error) => tracing::warn!(acquisition = %id, %error, "could not store progress"),
            }
        }
    }

    // ---- the loop ------------------------------------------------------------

    /// Runs until `shutdown` completes: subscribes to every download client,
    /// recovers what a restart interrupted, then reacts to wake-ups, client
    /// events and the clock. Slow work (resolving a link) runs alongside the
    /// loop, never inside it.
    pub async fn run(self: Arc<Self>, shutdown: impl Future<Output = ()> + Send) {
        let Some(mut wake_rx) = lock(&self.wake_rx).take() else {
            tracing::error!("the acquisition supervisor was started twice");
            return;
        };
        let mut streams: SelectAll<ClientEventStream> = SelectAll::new();
        let mut subscribed: HashMap<ClientId, usize> = HashMap::new();
        self.subscribe_new_clients(&mut streams, &mut subscribed);
        // Subscribed before recovering, so nothing that happens meanwhile is missed.
        match self.recover().await {
            Ok(report) => tracing::info!(?report, "acquisitions recovered"),
            Err(error) => tracing::error!(%error, "could not recover acquisitions"),
        }
        let mut in_flight = FuturesUnordered::new();
        let mut ticker = tokio::time::interval(self.config.tick);
        let mut last_scan = tokio::time::Instant::now();
        tokio::pin!(shutdown);
        loop {
            tokio::select! {
                () = &mut shutdown => {
                    self.import_shutdown.send_replace(true);
                    lock(&self.import_hooks).clear();
                    break;
                },
                Some(id) = wake_rx.recv() => in_flight.push(Arc::clone(&self).drive(id).boxed()),
                Some(event) = streams.next() => {
                    let supervisor = Arc::clone(&self);
                    in_flight.push(async move {
                        if let Err(error) = supervisor.on_client_event(event).await {
                            tracing::warn!(%error, "could not apply a download client event");
                        }
                    }.boxed());
                }
                Some(()) = in_flight.next() => {}
                _ = ticker.tick() => {
                    if let Err(error) = self.tick().await {
                        tracing::warn!(%error, "the acquisition timers failed");
                    }
                    if last_scan.elapsed() >= self.config.client_rescan {
                        last_scan = tokio::time::Instant::now();
                        self.subscribe_new_clients(&mut streams, &mut subscribed);
                    }
                }
            }
        }
    }

    async fn drive(self: Arc<Self>, id: AcquisitionId) {
        if let Err(error) = self.advance(&id).await {
            tracing::warn!(acquisition = %id, %error, "could not advance a download");
        }
    }

    /// Starts listening to download clients we are not listening to yet, or whose
    /// instance was rebuilt.
    fn subscribe_new_clients(
        &self,
        streams: &mut SelectAll<ClientEventStream>,
        subscribed: &mut HashMap<ClientId, usize>,
    ) {
        let mut seen = HashSet::new();
        for client in self.providers.clients() {
            let identity = Arc::as_ptr(&client).cast::<()>() as usize;
            seen.insert(client.id());
            if subscribed.get(&client.id()) != Some(&identity) {
                subscribed.insert(client.id(), identity);
                streams.push(client.events());
            }
        }
        subscribed.retain(|id, _| seen.contains(id));
    }
}

/// Locks a mutex, keeping the data if another thread panicked while holding it.
pub(super) fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
