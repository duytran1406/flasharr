//! The acquisition service: what the rest of the application calls.
//!
//! Creating an acquisition checks for duplicates, plans the ways to fetch it,
//! stores it as `Queued` and wakes the supervisor. Everything else (pause,
//! resume, cancel, retry, remove) is the supervisor's, so there is one writer of
//! state. Queries read the store.

use std::sync::Arc;

use super::{
    dedupe::{self, DuplicateCheck},
    labels::default_title,
    planner::plan_for,
    supervisor::Supervisor,
};
use crate::{
    domain::{
        acquisition::{validate_batch, Acquisition, AcquisitionState, Origin},
        ids::AcquisitionId,
        info_hash::InfoHash,
        locator::{Locator, SensitiveUrl, TorrentSource},
        media::{MediaRef, Target},
        CoreError,
    },
    ports::{AcquisitionFilter, IdGenerator, PageRequest},
};

/// The longest title a request may carry.
const MAX_TITLE_CHARS: usize = 200;

/// A request to fetch something.
#[derive(Debug, Clone)]
pub struct NewAcquisition {
    pub locator: Locator,
    pub origin: Origin,
    /// What to call it. Without one, a title is made from the link until the host
    /// says what the file is called.
    pub title: Option<String>,
    pub media: Option<MediaRef>,
    pub target: Option<Target>,
    /// The debrid provider that already holds a cached copy, when known. The
    /// planner uses it to prefer the debrid path over the native engine (B-TOR-07:
    /// building the plan makes no live calls).
    pub cache_hint: Option<crate::domain::ids::ProviderId>,
    /// Groups this acquisition with others from the same bulk request. Opaque
    /// to the server; at most 128 bytes (ADR 0017).
    pub batch_id: Option<String>,
    /// Display name of the batch. A name without a `batch_id` is refused.
    pub batch_name: Option<String>,
}

/// The answer to a request to fetch something.
#[derive(Debug, Clone, PartialEq)]
pub enum CreateOutcome {
    /// A new acquisition was created and queued.
    Created(Box<Acquisition>),
    /// The same thing is already being fetched; this is that acquisition.
    Duplicate(Box<Acquisition>),
}

/// Creates acquisitions, answers queries and forwards commands.
pub struct AcquisitionService {
    supervisor: Arc<Supervisor>,
    ids: Arc<dyn IdGenerator>,
    /// Two requests for the same link must not both pass the duplicate check.
    create_lock: tokio::sync::Mutex<()>,
}

impl AcquisitionService {
    pub fn new(supervisor: Arc<Supervisor>, ids: Arc<dyn IdGenerator>) -> Self {
        Self {
            supervisor,
            ids,
            create_lock: tokio::sync::Mutex::new(()),
        }
    }

    /// The supervisor behind this service, for starting its loop.
    pub fn supervisor(&self) -> &Arc<Supervisor> {
        &self.supervisor
    }

    /// The locator for a pasted link, when some link resolver handles it.
    ///
    /// A folder is tried before a file. The service names no provider: it asks
    /// every resolver whether it `handles` the locator. `None` when nothing does.
    pub fn locator_for_url(&self, url: &str) -> Option<Locator> {
        // A magnet URI is its own locator: the hash comes from the URI and the
        // planner routes it straight to the embedded BT engine.
        if url.starts_with("magnet:") {
            return Some(Locator::Torrent {
                info_hash: InfoHash::from_magnet(url),
                source: TorrentSource::Magnet {
                    uri: SensitiveUrl::new(url),
                },
            });
        }
        let resolvers = self.supervisor.providers.resolvers();
        [
            Locator::HostedFolder {
                url: SensitiveUrl::new(url),
            },
            Locator::HostedFile {
                url: SensitiveUrl::new(url),
            },
        ]
        .into_iter()
        .find(|locator| resolvers.iter().any(|resolver| resolver.handles(locator)))
    }

    /// Creates an acquisition, unless the same thing is already being fetched.
    ///
    /// `Unavailable` when no enabled account or client can fetch the locator;
    /// the message says what to configure.
    pub async fn create(&self, request: NewAcquisition) -> Result<CreateOutcome, CoreError> {
        let title = clean_title(request.title.as_deref())?;
        validate(&request.locator)?;
        validate_batch(request.batch_id.as_deref(), request.batch_name.as_deref())?;
        let _one_at_a_time = self.create_lock.lock().await;
        let repo = &*self.supervisor.repo;
        if let DuplicateCheck::Exists(existing) = dedupe::check(repo, &request.locator).await? {
            return Ok(CreateOutcome::Duplicate(existing));
        }
        let plan = plan_for(
            &request.locator,
            request.cache_hint.as_ref(),
            &*self.supervisor.providers,
        )?;
        let now = self.supervisor.now();
        let acquisition = Acquisition {
            id: AcquisitionId::new(self.ids.new_id())?,
            origin: request.origin,
            title: title.unwrap_or_else(|| default_title(&request.locator)),
            media: request.media,
            target: request.target,
            locator: request.locator,
            state: AcquisitionState::Queued,
            plan,
            error: None,
            created_at: now,
            updated_at: now,
            progress: None,
            files: Vec::new(),
            batch_id: request.batch_id,
            batch_name: request.batch_name,
        };
        repo.insert(&acquisition).await?;
        self.supervisor.publish_changed(&acquisition);
        self.supervisor.wake(&acquisition.id);
        Ok(CreateOutcome::Created(Box::new(acquisition)))
    }

    /// One acquisition. `NotFound` when there is none with this id.
    pub async fn get(&self, id: &AcquisitionId) -> Result<Acquisition, CoreError> {
        self.supervisor.load(id).await
    }

    /// A page of acquisitions, newest first, and the cursor of the next page.
    pub async fn list(
        &self,
        filter: &AcquisitionFilter,
        page: &PageRequest,
    ) -> Result<(Vec<Acquisition>, Option<String>), CoreError> {
        self.supervisor.repo.list(filter, page).await
    }

    pub async fn pause(&self, id: &AcquisitionId) -> Result<Acquisition, CoreError> {
        self.supervisor.pause(id).await
    }

    pub async fn resume(&self, id: &AcquisitionId) -> Result<Acquisition, CoreError> {
        self.supervisor.resume(id).await
    }

    pub async fn cancel(&self, id: &AcquisitionId) -> Result<Acquisition, CoreError> {
        self.supervisor.cancel(id).await
    }

    pub async fn retry(&self, id: &AcquisitionId) -> Result<Acquisition, CoreError> {
        self.supervisor.retry(id).await
    }

    pub async fn retry_placement(&self, id: &AcquisitionId) -> Result<Acquisition, CoreError> {
        self.supervisor.retry_placement(id).await
    }

    pub async fn remove(&self, id: &AcquisitionId) -> Result<(), CoreError> {
        self.supervisor.remove(id).await
    }
}

fn clean_title(title: Option<&str>) -> Result<Option<String>, CoreError> {
    let Some(title) = title.map(str::trim).filter(|title| !title.is_empty()) else {
        return Ok(None);
    };
    if title.chars().count() > MAX_TITLE_CHARS {
        return Err(CoreError::invalid(format!(
            "The title may have at most {MAX_TITLE_CHARS} characters."
        )));
    }
    Ok(Some(title.to_owned()))
}

fn validate(locator: &Locator) -> Result<(), CoreError> {
    let blank = match locator {
        Locator::HostedFile { url } | Locator::HostedFolder { url } => {
            url.expose().trim().is_empty()
        }
        Locator::DebridItem { remote_id, .. } => remote_id.trim().is_empty(),
        Locator::Torrent { .. } => false,
    };
    if blank {
        return Err(CoreError::invalid("Paste a link to download."));
    }
    Ok(())
}
