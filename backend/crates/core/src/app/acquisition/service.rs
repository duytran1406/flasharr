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
        CoreError,
        acquisition::{Acquisition, AcquisitionFile, AcquisitionState, Origin, validate_batch},
        ids::AcquisitionId,
        info_hash::InfoHash,
        locator::{
            Locator, MAX_TORRENT_BYTES, SensitiveUrl, StreamFormat, TorrentSource,
            decode_base64_bounded, parse_torrent_metadata,
        },
        media::{MediaRef, Target},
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
    /// Optional pre-known file list (e.g. from Smart Grab metadata or a
    /// `.torrent` file) shown immediately before the download client reports
    /// live progress.
    pub initial_files: Vec<AcquisitionFile>,
    /// Optional explicit torrent-relative file paths to download from a pack.
    pub selected_files: Vec<String>,
}

/// The answer to a request to fetch something.
#[derive(Debug, Clone, PartialEq)]
pub enum CreateOutcome {
    /// A new acquisition was created and queued.
    Created(Box<Acquisition>),
    /// The same thing is already being fetched; this is that acquisition.
    Duplicate(Box<Acquisition>),
}

/// Optional grab-time resolver that turns opaque provider-scoped references
/// (such as `prowlarr-ref://<id>`) into concrete torrent locators before
/// deduplication, planning, persistence, and download submission.
#[async_trait::async_trait]
pub trait TorrentLocatorResolver: Send + Sync {
    async fn resolve_locator(&self, locator: Locator) -> Result<Locator, CoreError>;
}

/// Creates acquisitions, answers queries and forwards commands.
pub struct AcquisitionService {
    supervisor: Arc<Supervisor>,
    ids: Arc<dyn IdGenerator>,
    locator_resolver: Option<Arc<dyn TorrentLocatorResolver>>,
    /// Two requests for the same link must not both pass the duplicate check.
    create_lock: tokio::sync::Mutex<()>,
}

impl AcquisitionService {
    pub fn new(supervisor: Arc<Supervisor>, ids: Arc<dyn IdGenerator>) -> Self {
        Self {
            supervisor,
            ids,
            locator_resolver: None,
            create_lock: tokio::sync::Mutex::new(()),
        }
    }

    /// Attaches a grab-time locator resolver invoked before dedupe and planning.
    #[must_use]
    pub fn with_locator_resolver(mut self, resolver: Arc<dyn TorrentLocatorResolver>) -> Self {
        self.locator_resolver = Some(resolver);
        self
    }

    /// The supervisor behind this service, for starting its loop.
    pub fn supervisor(&self) -> &Arc<Supervisor> {
        &self.supervisor
    }

    /// The locator for a pasted link, when some link resolver handles it.
    ///
    /// Magnets and `.torrent` HTTP(S) URLs become torrent locators directly;
    /// otherwise a folder is tried before a file. The service names no provider:
    /// it asks every resolver whether it `handles` the locator. `None` when
    /// nothing does.
    pub fn locator_for_url(&self, url: &str) -> Option<Locator> {
        let url = url.trim();
        if url.is_empty() {
            return None;
        }
        // A magnet URI is its own locator: the hash comes from the URI and the
        // planner routes it straight to the embedded BT engine.
        if url.len() >= 7 && url.as_bytes()[..7].eq_ignore_ascii_case(b"magnet:") {
            return Some(Locator::Torrent {
                info_hash: InfoHash::from_magnet(url),
                source: TorrentSource::Magnet {
                    uri: SensitiveUrl::new(url),
                },
            });
        }
        if is_http_torrent_url(url) {
            return Some(Locator::Torrent {
                info_hash: None,
                source: TorrentSource::TorrentUrl {
                    url: SensitiveUrl::new(url),
                },
            });
        }
        let resolvers = self.supervisor.providers.resolvers();
        if is_http_hls_url(url) {
            let stream_loc = Locator::Stream {
                url: SensitiveUrl::new(url),
                format: StreamFormat::Hls,
                is_hls: true,
                is_dash: false,
                required_headers: Vec::new(),
                ip_bound: false,
                source_id: None,
                stream_label: None,
            };
            if resolvers
                .iter()
                .any(|resolver| resolver.handles(&stream_loc))
            {
                return Some(stream_loc);
            }
        }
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
    pub async fn create(&self, mut request: NewAcquisition) -> Result<CreateOutcome, CoreError> {
        let title = clean_title(request.title.as_deref())?;
        validate(&request.locator)?;
        validate_batch(request.batch_id.as_deref(), request.batch_name.as_deref())?;
        if let Some(resolver) = &self.locator_resolver {
            request.locator = resolver.resolve_locator(request.locator).await?;
            validate(&request.locator)?;
        }
        let selected_files = clean_selected_files(&request.selected_files)?;
        let _one_at_a_time = self.create_lock.lock().await;
        let repo = &*self.supervisor.repo;
        if let DuplicateCheck::Exists(existing) = dedupe::check(
            repo,
            &request.locator,
            request.target.as_ref(),
            &selected_files,
        )
        .await?
        {
            return Ok(CreateOutcome::Duplicate(existing));
        }
        let mut plan = plan_for(
            &request.locator,
            request.cache_hint.as_ref(),
            &*self.supervisor.providers,
        )?;
        plan.set_selected_files(selected_files.clone());
        let mut initial_files = request.initial_files;
        let mut fallback_title = None;
        if initial_files.is_empty() {
            if let Locator::Torrent {
                source: TorrentSource::TorrentBytes { bytes_base64, .. },
                ..
            } = &request.locator
            {
                if let Ok(bytes) = decode_base64_bounded(bytes_base64, MAX_TORRENT_BYTES) {
                    if let Ok(meta) = parse_torrent_metadata(&bytes) {
                        fallback_title = meta.name;
                        let paths: Vec<String> =
                            meta.files.iter().map(|f| f.path.clone()).collect();
                        let allowed =
                            crate::domain::release::file_select::select_torrent_file_indices(
                                &paths,
                                request.target.as_ref(),
                                &selected_files,
                            )
                            .map_err(CoreError::invalid)?;
                        initial_files = meta
                            .files
                            .into_iter()
                            .enumerate()
                            .filter(|(idx, _)| {
                                allowed.as_ref().is_none_or(|list| list.contains(idx))
                            })
                            .map(|(_, file)| AcquisitionFile {
                                name: file.path,
                                size_bytes: (file.size_bytes > 0).then_some(file.size_bytes),
                                placed_path: None,
                                tracking: None,
                            })
                            .collect();
                    }
                }
            }
        }
        let now = self.supervisor.now();
        let acquisition = Acquisition {
            id: AcquisitionId::new(self.ids.new_id())?,
            origin: request.origin,
            title: title
                .or(fallback_title)
                .unwrap_or_else(|| default_title(&request.locator)),
            media: request.media,
            target: request.target,
            locator: request.locator,
            state: AcquisitionState::Queued,
            plan,
            error: None,
            created_at: now,
            updated_at: now,
            progress: None,
            files: initial_files,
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

    pub async fn resolve_conflicts(
        &self,
        id: &AcquisitionId,
        decisions: std::collections::BTreeMap<String, crate::domain::plan::ConflictResolution>,
    ) -> Result<Acquisition, CoreError> {
        self.supervisor.resolve_conflicts(id, decisions).await
    }

    pub async fn remove(&self, id: &AcquisitionId) -> Result<(), CoreError> {
        self.supervisor.remove(id).await
    }
}

fn clean_selected_files(raw: &[String]) -> Result<Vec<String>, CoreError> {
    let mut out = Vec::with_capacity(raw.len());
    for item in raw {
        let Some(norm) = crate::domain::release::file_select::normalize_selected_path(item) else {
            return Err(CoreError::invalid(
                "One of the selected torrent file paths is invalid.",
            ));
        };
        if !out
            .iter()
            .any(|existing: &String| existing.eq_ignore_ascii_case(&norm))
        {
            out.push(norm);
        }
    }
    Ok(out)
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

fn is_http_torrent_url(url: &str) -> bool {
    let bytes = url.as_bytes();
    let rest = if bytes.len() > 8 && bytes[..8].eq_ignore_ascii_case(b"https://") {
        &url[8..]
    } else if bytes.len() > 7 && bytes[..7].eq_ignore_ascii_case(b"http://") {
        &url[7..]
    } else {
        return false;
    };
    let Some((host, path_and_more)) = rest.split_once('/') else {
        return false;
    };
    if host.is_empty() {
        return false;
    }
    let path = path_and_more.split(['?', '#']).next().unwrap_or("");
    let file_segment = path.rsplit('/').next().unwrap_or(path).as_bytes();
    file_segment.len() > b".torrent".len()
        && file_segment[file_segment.len() - 8..].eq_ignore_ascii_case(b".torrent")
}

fn is_http_hls_url(url: &str) -> bool {
    let bytes = url.as_bytes();
    let rest = if bytes.len() > 8 && bytes[..8].eq_ignore_ascii_case(b"https://") {
        &url[8..]
    } else if bytes.len() > 7 && bytes[..7].eq_ignore_ascii_case(b"http://") {
        &url[7..]
    } else {
        return false;
    };
    let Some((host, path_and_more)) = rest.split_once('/') else {
        return false;
    };
    if host.is_empty() {
        return false;
    }
    let path = path_and_more.split(['?', '#']).next().unwrap_or("");
    let file_segment = path.rsplit('/').next().unwrap_or(path).as_bytes();
    file_segment.len() > b".m3u8".len()
        && file_segment[file_segment.len() - 5..].eq_ignore_ascii_case(b".m3u8")
}

fn validate(locator: &Locator) -> Result<(), CoreError> {
    super::stream_only_guard::ensure_downloadable(locator)?;
    let blank = match locator {
        Locator::HostedFile { url } | Locator::HostedFolder { url } => {
            url.expose().trim().is_empty()
        }
        Locator::DebridItem { remote_id, .. } => remote_id.trim().is_empty(),
        Locator::Stream { is_dash: true, .. } => {
            return Err(CoreError::invalid(
                "DASH (.mpd) streams are not yet supported for file downloads.",
            ));
        }
        Locator::Stream { url, .. } => url.expose().trim().is_empty(),
        Locator::Torrent {
            source: TorrentSource::Magnet { uri },
            ..
        } => uri.expose().trim().is_empty(),
        Locator::Torrent {
            source: TorrentSource::TorrentUrl { url },
            ..
        } => url.expose().trim().is_empty(),
        Locator::Torrent {
            source: TorrentSource::TorrentBytes { bytes_base64, .. },
            ..
        } => bytes_base64.trim().is_empty(),
    };
    if blank {
        return Err(CoreError::invalid("Paste a link to download."));
    }
    Ok(())
}
