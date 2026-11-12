//! Which jobs run: queue order, the concurrency limit, and what happens when a
//! run ends.
//!
//! The scheduler owns the table of jobs, so the limit holds exactly: lowering it
//! pre-empts the most recently started downloads, which go back to the queue and
//! later resume from their partial files (bug B-ACQ-11: the legacy engine
//! started duplicate workers and ran more downloads than configured).

use std::{collections::HashMap, path::PathBuf, sync::Arc};

use flasharr_core::{
    domain::{event::Progress, CoreError},
    ports::{ClientEvent, ClientItem, ClientItemState, ClientRef},
};
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

use crate::{
    client::Engine,
    job::Job,
    progress::Tracker,
    runner::{self, RunEnd},
};

/// Every job the engine knows, by acquisition id.
#[derive(Debug)]
pub(crate) struct Inner {
    pub root: PathBuf,
    pub max_concurrent: usize,
    next_seq: u64,
    pub jobs: HashMap<String, Entry>,
}

#[derive(Debug)]
pub(crate) struct Entry {
    pub job: Arc<Job>,
    pub state: EntryState,
    /// Place in the queue; lower runs first among equal sizes.
    pub seq: u64,
    pub tracker: Tracker,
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
            next_seq: 0,
            jobs: HashMap::new(),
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
        let mut queued: Vec<(u64, u64, String)> = inner
            .jobs
            .iter()
            .filter(|(_, entry)| matches!(entry.state, EntryState::Queued))
            .map(|(key, entry)| {
                // Smallest remaining first, unknown sizes first, then arrival
                // (`specs/acquisition.md` rule 12).
                let remaining = entry.job.remaining_bytes().unwrap_or(0);
                (remaining, entry.seq, key.clone())
            })
            .collect();
        queued.sort();
        for (_, _, key) in queued.into_iter().take(free) {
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
            EntryState::Running(run) => run.stop,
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
                entry.tracker.last_speed()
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
        ClientItem {
            reference: self.reference(key),
            acquisition: Some(entry.job.acquisition.clone()),
            state,
            progress,
            content_path: Some(entry.job.folder.display().to_string()),
        }
    }

    pub(crate) fn reference(&self, key: &str) -> ClientRef {
        ClientRef {
            client: self.id.clone(),
            remote_id: key.to_owned(),
        }
    }
}
