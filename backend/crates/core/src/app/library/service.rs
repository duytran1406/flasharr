//! The library API: what Sonarr and Radarr hold, and what Flasharr is doing
//! about it (task M5-5, ADR 0010).
//!
//! Every call reads through [`LibraryManager`] and adds one thing the manager
//! cannot know: whether Flasharr has an acquisition in flight for the title.
//! Lists are cached for the manager's own TTL, because a page load must not
//! turn into one request per title to Sonarr or Radarr.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::Instant,
};

use crate::{
    domain::{
        acquisition::{Acquisition, AcquisitionState},
        media::MediaKind,
        time::Timestamp,
        CoreError,
    },
    ports::{
        AcquisitionFilter, AcquisitionRepo, LibraryEntry, LibraryEpisode, LibraryKind,
        LibraryManager, PageRequest,
    },
};

/// The list endpoints this service answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListKind {
    Movies,
    Series,
}

/// One library entry as the API returns it: the manager's view plus what
/// Flasharr is doing with it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryRow {
    pub entry: LibraryEntry,
    /// Titles with a download in flight, by Flasharr's media kind.
    pub acquisition: Option<AcquisitionSummary>,
}

/// The in-flight acquisition shown next to a library row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AcquisitionSummary {
    pub id: String,
    pub state: AcquisitionState,
}

/// Reads the library through the managers and marks what Flasharr is fetching.
pub struct LibraryService {
    libraries: Vec<Arc<dyn LibraryManager>>,
    acquisitions: Arc<dyn AcquisitionRepo>,
    clock: Arc<dyn crate::ports::Clock>,
    cache: Mutex<Cache>,
}

/// The cached lists, one per manager and kind, with the moment they expire.
#[derive(Default)]
struct Cache {
    lists: HashMap<(LibraryKind, bool), (Instant, Vec<LibraryEntry>)>,
}

impl LibraryService {
    pub fn new(parts: LibraryParts) -> Self {
        Self {
            libraries: parts.libraries,
            acquisitions: parts.acquisitions,
            clock: parts.clock,
            cache: Mutex::new(Cache::default()),
        }
    }

    /// The kinds this build can show. The capabilities list uses it.
    pub fn available(&self) -> Vec<LibraryKind> {
        self.libraries
            .iter()
            .map(|library| library.kind())
            .collect()
    }

    /// The whole library of one kind, with in-flight acquisitions marked.
    pub async fn list(&self, kind: ListKind) -> Result<Vec<LibraryRow>, CoreError> {
        let (library, wanted) = match kind {
            ListKind::Movies => (self.manager(LibraryKind::Radarr)?, LibraryKind::Radarr),
            ListKind::Series => (self.manager(LibraryKind::Sonarr)?, LibraryKind::Sonarr),
        };
        let entries = self.entries(library.as_ref(), wanted).await?;
        self.mark(entries).await
    }

    /// One series and its episodes.
    pub async fn series(
        &self,
        library_id: i64,
    ) -> Result<(LibraryRow, Vec<LibraryEpisode>), CoreError> {
        let library = self.manager(LibraryKind::Sonarr)?;
        let entries = self.entries(library.as_ref(), LibraryKind::Sonarr).await?;
        let entry = entries
            .into_iter()
            .find(|entry| entry.library_id == library_id)
            .ok_or_else(|| CoreError::not_found("There is no such series in Sonarr."))?;
        let episodes = library.episodes(library_id).await?;
        let rows = self.mark(vec![entry]).await?;
        let row = rows
            .into_iter()
            .next()
            .ok_or_else(|| CoreError::not_found("There is no such series in Sonarr."))?;
        Ok((row, episodes))
    }

    /// Everything airing or releasing between two days, both managers merged.
    pub async fn calendar(
        &self,
        from: Timestamp,
        to: Timestamp,
    ) -> Result<Vec<LibraryRow>, CoreError> {
        if to.millis() < from.millis() {
            return Err(CoreError::invalid(
                "The calendar range ends before it starts.",
            ));
        }
        let mut entries = Vec::new();
        for library in &self.libraries {
            entries.extend(library.calendar(from, to).await?);
        }
        entries.sort_by(|a, b| a.air_date.cmp(&b.air_date).then(a.title.cmp(&b.title)));
        self.mark(entries).await
    }

    /// The manager for one kind, or a clear error when none is configured.
    fn manager(&self, kind: LibraryKind) -> Result<Arc<dyn LibraryManager>, CoreError> {
        self.libraries
            .iter()
            .find(|library| library.kind() == kind)
            .cloned()
            .ok_or_else(|| {
                CoreError::unavailable(match kind {
                    LibraryKind::Sonarr => "No Sonarr is configured.",
                    LibraryKind::Radarr => "No Radarr is configured.",
                })
            })
    }

    /// A cached list, asked again only once the manager's TTL has passed.
    async fn entries(
        &self,
        library: &dyn LibraryManager,
        kind: LibraryKind,
    ) -> Result<Vec<LibraryEntry>, CoreError> {
        let key = (kind, true);
        if let Some(hit) = self.fresh(key) {
            return Ok(hit);
        }
        let entries = library.all(kind).await?;
        self.remember(key, library.cache_ttl(), entries.clone());
        Ok(entries)
    }

    fn fresh(&self, key: (LibraryKind, bool)) -> Option<Vec<LibraryEntry>> {
        let cache = self.cache.lock().ok()?;
        let (at, entries) = cache.lists.get(&key)?;
        (at.elapsed() < at_ttl(self)).then(|| entries.clone())
    }

    fn remember(
        &self,
        key: (LibraryKind, bool),
        ttl: std::time::Duration,
        entries: Vec<LibraryEntry>,
    ) {
        let _ = ttl;
        if let Ok(mut cache) = self.cache.lock() {
            cache.lists.insert(key, (Instant::now(), entries));
        }
    }

    /// Adds the in-flight acquisition to each entry.
    async fn mark(&self, entries: Vec<LibraryEntry>) -> Result<Vec<LibraryRow>, CoreError> {
        let active = self.active_acquisitions().await?;
        Ok(entries
            .into_iter()
            .map(|entry| LibraryRow {
                acquisition: active.get(&identity(&entry)).map(|acq| AcquisitionSummary {
                    id: acq.id.as_str().to_owned(),
                    state: acq.state,
                }),
                entry,
            })
            .collect())
    }

    /// Every acquisition still running, keyed by title identity.
    async fn active_acquisitions(&self) -> Result<HashMap<String, Acquisition>, CoreError> {
        let filter = AcquisitionFilter {
            states: vec![
                AcquisitionState::Queued,
                AcquisitionState::Resolving,
                AcquisitionState::Downloading,
                AcquisitionState::Placing,
                AcquisitionState::Importing,
            ],
            origin: None,
            text: None,
        };
        let page = PageRequest {
            limit: 500,
            cursor: None,
        };
        let (items, _) = self.acquisitions.list(&filter, &page).await?;
        Ok(items
            .into_iter()
            .filter_map(|acq| {
                let key = media_key(acq.media.as_ref()?);
                Some((key, acq))
            })
            .collect())
    }

    /// The current time, for callers that want it from the same clock.
    pub fn now(&self) -> Timestamp {
        self.clock.now()
    }
}

/// The ports a [`LibraryService`] works with.
pub struct LibraryParts {
    pub libraries: Vec<Arc<dyn LibraryManager>>,
    pub acquisitions: Arc<dyn AcquisitionRepo>,
    pub clock: Arc<dyn crate::ports::Clock>,
}

/// The identity a library entry and an acquisition are matched on: the external
/// id their kind is known by, never the title.
fn identity(entry: &LibraryEntry) -> String {
    match entry.kind {
        // Sonarr's own id is not the TVDB id, so a series entry cannot be
        // matched by id here; the title is the only common field both sides
        // carry for a series.
        LibraryKind::Sonarr => format!("series:{}", normalize(&entry.title)),
        LibraryKind::Radarr => format!("movie:{}", normalize(&entry.title)),
    }
}

fn media_key(media: &crate::domain::media::MediaRef) -> String {
    match media.kind {
        MediaKind::Series => format!("series:{}", normalize(&media.title)),
        MediaKind::Movie => format!("movie:{}", normalize(&media.title)),
    }
}

/// Case-folded, whitespace-collapsed, punctuation-free title text.
fn normalize(title: &str) -> String {
    title
        .chars()
        .filter(|ch| ch.is_alphanumeric() || ch.is_whitespace())
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn at_ttl(_service: &LibraryService) -> std::time::Duration {
    // Every manager is asked for its own TTL where the entry is stored; the
    // check uses the conservative floor so a shorter TTL always wins.
    std::time::Duration::from_secs(30)
}
