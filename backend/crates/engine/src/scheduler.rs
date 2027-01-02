//! Which jobs run: queue order, the concurrency limit, and what happens when a
//! run ends.
//!
//! The scheduler owns the table of jobs, so the limit holds exactly: lowering it
//! pre-empts the most recently started downloads, which go back to the queue and
//! later resume from their partial files (bug B-ACQ-11: the legacy engine
//! started duplicate workers and ran more downloads than configured).

use std::{collections::HashMap, path::PathBuf, sync::Arc, time::Instant};

use flasharr_core::{
    domain::{event::Progress, CoreError},
    ports::{ClientEvent, ClientFileSnapshot, ClientItem, ClientItemState, ClientRef},
};
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

use crate::{
    bt::ManagedTorrentHandle,
    client::Engine,
    job::Job,
    progress::Tracker,
    runner::{self, RunEnd},
};

/// Active post-completion BitTorrent seeding record retained after download completion.
pub(crate) struct SeedingEntry {
    pub job: Arc<Job>,
    pub handle: ManagedTorrentHandle,
    pub started_at: Instant,
}

impl std::fmt::Debug for SeedingEntry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SeedingEntry")
            .field("folder", &self.job.folder)
            .field("started_at", &self.started_at)
            .finish()
    }
}

/// Every job the engine knows, by acquisition id.
#[derive(Debug)]
pub(crate) struct Inner {
    pub root: PathBuf,
    pub max_concurrent: usize,
    pub seed_ratio_limit: f64,
    pub seed_time_minutes: u32,
    pub cleanup_staging_on_seed_stop: bool,
    next_seq: u64,
    pub jobs: HashMap<String, Entry>,
    pub seeding: HashMap<String, SeedingEntry>,
}

#[derive(Debug)]
pub(crate) struct Entry {
    pub job: Arc<Job>,
    pub state: EntryState,
    /// Place in the queue; lower runs first among equal sizes.
    pub seq: u64,
    pub tracker: Tracker,
    pub last_files: Vec<ClientFileSnapshot>,
    pub last_title: Option<String>,
}

#[derive(Debug)]
pub(crate) enum EntryState {
    Queued,
    Running(Running),
    Paused,
    Finished,
    Errored(CoreError),
}

#[derive(Debug)]
pub(crate) struct Running {
    started: u64,
    pub cancel: CancellationToken,
    /// Why the run is being stopped, when it is.
    pub stop: Option<StopReason>,
    pub handle: Option<JoinHandle<()>>,
}

impl Drop for Running {
    fn drop(&mut self) {
        // Guarantee that any child tasks or samplers tied to this run's
        // CancellationToken terminate whenever the run leaves Running state.
        self.cancel.cancel();
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StopReason {
    Pause,
    /// Over the concurrency limit: back to the queue.
    Preempt,
    Remove,
}

impl Inner {
    pub fn new(root: PathBuf, max_concurrent: usize) -> Self {
        Self {
            root,
            max_concurrent: max_concurrent.max(1),
            seed_ratio_limit: 1.0,
            seed_time_minutes: 0,
            cleanup_staging_on_seed_stop: true,
            next_seq: 0,
            jobs: HashMap::new(),
            seeding: HashMap::new(),
        }
    }

    pub fn next_seq(&mut self) -> u64 {
        self.next_seq += 1;
        self.next_seq
    }

    pub fn insert(&mut self, key: String, job: Job) {
        let seq = self.next_seq();
        self.jobs.insert(
            key,
            Entry {
                job: Arc::new(job),
                state: EntryState::Queued,
                seq,
                tracker: Tracker::default(),
                last_files: Vec::new(),
                last_title: None,
            },
        );
    }

    /// Jobs currently running, including those asked to stop that have not yet.
    pub fn running(&self) -> usize {
        self.jobs
            .values()
            .filter(|entry| matches!(entry.state, EntryState::Running(_)))
            .count()
    }
}

impl Engine {
    /// Starts queued jobs up to the limit, and pre-empts the newest runs above it.
    pub(crate) fn pump(&self, inner: &mut Inner) {
        self.preempt_excess(inner);
        let free = inner.max_concurrent.saturating_sub(inner.running());
        if free == 0 {
            return;
        }
        let mut queued: Vec<(bool, u64, u64, String)> = inner
            .jobs
            .iter()
            .filter(|(_, entry)| matches!(entry.state, EntryState::Queued))
            .map(|(key, entry)| {
                // Known-size jobs run ahead of unknown-size torrent metadata waits
                // so stalled magnets cannot starve active HTTP/debrid downloads.
                let is_unknown_torrent = matches!(
                    entry.job.payload,
                    flasharr_core::ports::JobPayload::Torrent(_)
                ) && entry.job.total_bytes().is_none();
                let remaining = entry.job.remaining_bytes().unwrap_or(0);
                (is_unknown_torrent, remaining, entry.seq, key.clone())
            })
            .collect();
        queued.sort();
        for (_, _, _, key) in queued.into_iter().take(free) {
            self.start(inner, &key);
        }
    }

    fn preempt_excess(&self, inner: &mut Inner) {
        let mut live: Vec<(u64, String)> = inner
            .jobs
            .iter()
            .filter_map(|(key, entry)| match &entry.state {
                EntryState::Running(run) if run.stop.is_none() => Some((run.started, key.clone())),
                _ => None,
            })
            .collect();
        if live.len() <= inner.max_concurrent {
            return;
        }
        live.sort();
        for (_, key) in live.split_off(inner.max_concurrent) {
            if let Some(Entry {
                state: EntryState::Running(run),
                ..
            }) = inner.jobs.get_mut(&key)
            {
                run.stop = Some(StopReason::Preempt);
                run.cancel.cancel();
            }
        }
    }

    fn start(&self, inner: &mut Inner, key: &str) {
        let Some(engine) = self.me.upgrade() else {
            return;
        };
        let started = inner.next_seq();
        let Some(entry) = inner.jobs.get_mut(key) else {
            return;
        };
        let cancel = CancellationToken::new();
        let job = Arc::clone(&entry.job);
        let run = Arc::clone(&self.run);
        let token = cancel.clone();
        let owned_key = key.to_owned();
        let handle = tokio::spawn(async move {
            let end = runner::run_job(&run, &job, &token).await;
            engine.finished(&owned_key, end);
        });
        entry.state = EntryState::Running(Running {
            started,
            cancel,
            stop: None,
            handle: Some(handle),
        });
        let item = self.item(key, entry);
        self.emit(ClientEvent::Changed(item));
    }

    /// Records how a run ended and starts the next queued job.
    fn finished(&self, key: &str, end: RunEnd) {
        let mut inner = self.lock();
        let Some(entry) = inner.jobs.get_mut(key) else {
            return;
        };
        let stop = match &entry.state {
            EntryState::Running(run) => {
                run.cancel.cancel();
                run.stop
            }
            _ => return,
        };
        entry.state = match (stop, end) {
            // The remover awaits this run and then drops the entry.
            (Some(StopReason::Remove), _) => return,
            (Some(StopReason::Pause), _) | (None, RunEnd::Stopped) => EntryState::Paused,
            (Some(StopReason::Preempt), _) => EntryState::Queued,
            (None, RunEnd::Finished) => EntryState::Finished,
            (None, RunEnd::Failed(error)) => EntryState::Errored(error),
        };
        let item = self.item(key, entry);
        self.emit(ClientEvent::Changed(item));
        self.pump(&mut inner);
    }

    /// The job as the client port reports it.
    pub(crate) fn item(&self, key: &str, entry: &mut Entry) -> ClientItem {
        let running = matches!(entry.state, EntryState::Running(_));
        let progress = Progress {
            done_bytes: entry.tracker.observe(entry.job.done_bytes()),
            total_bytes: entry.job.total_bytes(),
            bytes_per_sec: if running {
                entry
                    .job
                    .bt_speed_bps()
                    .unwrap_or_else(|| entry.tracker.last_speed())
            } else {
                0
            },
        };
        self.item_with(key, entry, progress)
    }

    pub(crate) fn item_with(&self, key: &str, entry: &Entry, progress: Progress) -> ClientItem {
        let state = match &entry.state {
            EntryState::Queued => ClientItemState::Queued,
            EntryState::Running(_) => ClientItemState::Downloading,
            EntryState::Paused => ClientItemState::Paused,
            EntryState::Finished => ClientItemState::Finished,
            EntryState::Errored(error) => ClientItemState::Errored {
                message: error.message().to_owned(),
                class: error.class().clone(),
            },
        };
        let (files, title) = self.snapshot_metadata(&entry.job);
        ClientItem {
            reference: self.reference(key),
            acquisition: Some(entry.job.acquisition.clone()),
            state,
            progress,
            content_path: Some(entry.job.folder.display().to_string()),
            files,
            title,
        }
    }

    fn snapshot_metadata(&self, job: &Job) -> (Vec<ClientFileSnapshot>, Option<String>) {
        if matches!(job.payload, flasharr_core::ports::JobPayload::Torrent(_)) {
            let bt = self
                .run
                .bt
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .clone();
            return bt
                .and_then(|bt| {
                    bt.handle(&job.payload, &job.folder.display().to_string())
                        .map(|handle| (bt.files_of(&handle), bt.name_of(&handle)))
                })
                .unwrap_or_default();
        }
        let files = job
            .files
            .iter()
            .filter_map(|file| {
                let name = file
                    .path
                    .strip_prefix(&job.folder)
                    .ok()?
                    .to_str()?
                    .to_owned();
                let ready = file.ready.load(std::sync::atomic::Ordering::Acquire);
                let size = file.size.load(std::sync::atomic::Ordering::Relaxed);
                Some(ClientFileSnapshot {
                    name,
                    index: None,
                    total_bytes: (size > 0).then_some(size),
                    done_bytes: file.done.load(std::sync::atomic::Ordering::Relaxed),
                    selected: true,
                    ready,
                })
            })
            .collect();
        (files, None)
    }

    pub(crate) fn reference(&self, key: &str) -> ClientRef {
        ClientRef {
            client: self.id.clone(),
            remote_id: key.to_owned(),
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use std::time::Duration;

    use flasharr_core::{
        domain::{
            ids::{AcquisitionId, ClientId},
            locator::{Locator, SensitiveUrl, TorrentSource},
        },
        ports::{ClientJob, DownloadClient, JobPayload},
    };
    use futures_util::StreamExt;

    use super::*;
    use crate::{client::EngineConfig, settings::DownloadSettings};

    #[tokio::test]
    async fn file_changes_publish_when_aggregate_does_not_change() {
        use flasharr_core::ports::DirectLink;
        use std::sync::atomic::Ordering;
        let root = tempfile::tempdir().unwrap();
        let engine = Engine::new(
            ClientId::new("engine").unwrap(),
            EngineConfig::default(),
            Arc::new(|_| None),
        )
        .unwrap();
        let client_job = ClientJob {
            acquisition: AcquisitionId::new("files").unwrap(),
            payload: JobPayload::Links(
                ["01.mkv", "02.mkv"]
                    .into_iter()
                    .map(|name| DirectLink {
                        url: SensitiveUrl::new("http://localhost/unused"),
                        file_name: name.to_owned(),
                        size_bytes: Some(100),
                        expires_at: None,
                        reusable: false,
                        checksum: None,
                        headers: Vec::new(),
                        stream_kind: flasharr_core::ports::DirectLinkKind::File,
                    })
                    .collect(),
            ),
            folder: "files".to_owned(),
            label: String::new(),
            resolver: None,
            target: None,
            selected_files: Vec::new(),
        };
        let job = Job::from_client_job(&client_job, root.path()).unwrap();
        {
            let mut inner = engine.lock();
            inner.insert("files".to_owned(), job);
            inner.jobs.get_mut("files").unwrap().state = EntryState::Running(Running {
                started: 1,
                cancel: CancellationToken::new(),
                stop: None,
                handle: None,
            });
        }
        let mut events = engine.events();
        let now = Instant::now();
        engine.tick(now);
        let initial = events.next().await.unwrap();
        {
            let inner = engine.lock();
            inner.jobs["files"].job.files[0]
                .ready
                .store(true, Ordering::Release);
        }
        engine.tick(now);
        let changed = tokio::time::timeout(Duration::from_secs(1), events.next())
            .await
            .unwrap()
            .unwrap();
        let (ClientEvent::Changed(initial), ClientEvent::Changed(changed)) = (initial, changed)
        else {
            panic!("expected changed events")
        };
        assert_eq!(initial.progress, changed.progress);
        assert!(!initial.files[0].ready && changed.files[0].ready);
        assert!(!changed.files[1].ready);
        assert_eq!(changed.files[0].name, "01.mkv");
    }

    #[test]
    fn dropping_running_state_cancels_its_token_and_children() {
        let cancel = CancellationToken::new();
        let child = cancel.child_token();
        let running = Running {
            started: 1,
            cancel: cancel.clone(),
            stop: None,
            handle: None,
        };
        assert!(!cancel.is_cancelled());
        assert!(!child.is_cancelled());
        drop(running);
        assert!(cancel.is_cancelled());
        assert!(child.is_cancelled());
    }

    #[tokio::test]
    async fn torrent_failure_cancels_run_token_and_reflects_updated_download_root() {
        let updated_dir = tempfile::tempdir().unwrap();
        let engine = Engine::new(
            ClientId::new("engine").unwrap(),
            EngineConfig {
                retry_delay_override: Some(Duration::from_millis(5)),
                ..EngineConfig::default()
            },
            Arc::new(|_| None),
        )
        .unwrap();
        // Update download_root dynamically after Engine::new (Bt intentionally None
        // to trigger immediate RunEnd::Failed on run_torrent).
        engine.apply_settings(&DownloadSettings {
            download_root: updated_dir.path().display().to_string(),
            ..DownloadSettings::default()
        });

        let mut events = engine.events();
        let job = ClientJob {
            acquisition: AcquisitionId::new("acq-sched-bt").unwrap(),
            payload: JobPayload::Torrent(Locator::Torrent {
                info_hash: None,
                source: TorrentSource::Magnet {
                    uri: SensitiveUrl::new(
                        "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567",
                    ),
                },
            }),
            folder: "acq-sched-bt".to_owned(),
            label: "flasharr".to_owned(),
            resolver: None,
            target: None,
            selected_files: Vec::new(),
        };
        engine.submit(&job).await.unwrap();

        let expected_path = updated_dir
            .path()
            .join("acq-sched-bt")
            .display()
            .to_string();
        let mut saw_errored = false;
        for _ in 0..10 {
            let ev = tokio::time::timeout(Duration::from_secs(2), events.next())
                .await
                .unwrap()
                .unwrap();
            if let ClientEvent::Changed(item) = ev {
                assert_eq!(item.content_path.as_deref(), Some(expected_path.as_str()));
                if matches!(item.state, ClientItemState::Errored { .. }) {
                    saw_errored = true;
                    break;
                }
            }
        }
        assert!(saw_errored);
        assert_eq!(engine.lock().running(), 0);
    }

    #[tokio::test]
    async fn torrent_live_speed_publishes_smoothly_between_piece_boundaries() {
        use std::sync::atomic::Ordering;

        let root = tempfile::tempdir().unwrap();
        let engine = Engine::new(
            ClientId::new("engine").unwrap(),
            EngineConfig::default(),
            Arc::new(|_| None),
        )
        .unwrap();
        let client_job = ClientJob {
            acquisition: AcquisitionId::new("acq-bt-speed").unwrap(),
            payload: JobPayload::Torrent(Locator::Torrent {
                info_hash: None,
                source: TorrentSource::Magnet {
                    uri: SensitiveUrl::new(
                        "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567",
                    ),
                },
            }),
            folder: "acq-bt-speed".to_owned(),
            label: "flasharr".to_owned(),
            resolver: None,
            target: None,
            selected_files: Vec::new(),
        };
        let job = Job::from_client_job(&client_job, root.path()).unwrap();
        job.bt_done.store(16_777_216, Ordering::Relaxed);
        job.bt_total.store(100_000_000, Ordering::Relaxed);
        job.bt_speed.store(5_000_000, Ordering::Relaxed);
        {
            let mut inner = engine.lock();
            inner.insert("acq-bt-speed".to_owned(), job);
            inner.jobs.get_mut("acq-bt-speed").unwrap().state = EntryState::Running(Running {
                started: 1,
                cancel: CancellationToken::new(),
                stop: None,
                handle: None,
            });
        }
        let mut events = engine.events();
        engine.tick(Instant::now());
        let ev = tokio::time::timeout(Duration::from_secs(1), events.next())
            .await
            .unwrap()
            .unwrap();
        let ClientEvent::Changed(item) = ev else {
            panic!("expected changed event");
        };
        assert_eq!(item.progress.done_bytes, 16_777_216);
        assert_eq!(item.progress.total_bytes, Some(100_000_000));
        assert_eq!(item.progress.bytes_per_sec, 5_000_000);
    }
}
