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

impl ListKind {
    /// Which manager kind answers this list.
    pub fn manager_kind(self) -> LibraryKind {
        match self {
            Self::Movies => LibraryKind::Radarr,
            Self::Series => LibraryKind::Sonarr,
        }
    }
}

/// One library entry as the API returns it: the manager's view plus what
/// Flasharr is doing with it.
#[derive(Debug, Clone, PartialEq)]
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

/// What a list sort orders on (M7-6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ListSort {
    #[default]
    Title,
    Year,
    /// Largest first when descending.
    Size,
    /// Series missing episodes first when descending.
    Missing,
}

/// Which way a sort runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SortDir {
    #[default]
    Asc,
    Desc,
}

/// The status row a list keeps (M7-6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StatusFilter {
    /// Everything.
    #[default]
    All,
    /// Series `continuing`, or a movie with a file.
    Continuing,
    /// Series `ended`, or a movie without a file.
    Ended,
    /// No file yet.
    Missing,
    /// Every episode has a file, or the movie has a file.
    Complete,
    Monitored,
}

/// A filter and sort over one library list (M7-6).
#[derive(Debug, Clone, PartialEq, Default, serde::Deserialize)]
pub struct ListQuery {
    /// Case-insensitive substring match on the title.
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub status: StatusFilter,
    /// Inclusive release-year bounds.
    #[serde(default)]
    pub year_from: Option<u16>,
    #[serde(default)]
    pub year_to: Option<u16>,
    /// Inclusive rating bounds, 0-10.
    #[serde(default)]
    pub rating_min: Option<f32>,
    #[serde(default)]
    pub rating_max: Option<f32>,
    /// Genre labels; a row must match all of them.
    #[serde(default)]
    pub genres: Vec<String>,
    #[serde(default)]
    pub sort: ListSort,
    #[serde(default)]
    pub dir: SortDir,
}

impl ListQuery {
    /// True when any filter or a non-default sort was requested. A query
    /// with nothing set costs nothing — callers pass `None` for it.
    pub fn non_empty(&self) -> bool {
        self.text.is_some()
            || self.status != StatusFilter::All
            || self.year_from.is_some()
            || self.year_to.is_some()
            || self.rating_min.is_some()
            || self.rating_max.is_some()
            || !self.genres.is_empty()
            || self.sort != ListSort::Title
            || self.dir != SortDir::Asc
    }

    /// Filters, then sorts, a list of rows.
    pub fn apply(&self, rows: Vec<LibraryRow>) -> Vec<LibraryRow> {
        let text = self.text.as_deref().map(str::to_lowercase);
        let mut kept: Vec<LibraryRow> = rows
            .into_iter()
            .filter(|row| self.keeps_text(row, text.as_deref()))
            .filter(|row| self.keeps_year(row))
            .filter(|row| self.keeps_rating(row))
            .filter(|row| self.keeps_genres(row))
            .filter(|row| self.keeps_status(row))
            .collect();
        self.sort_rows(&mut kept);
        kept
    }

    fn keeps_text(&self, row: &LibraryRow, text: Option<&str>) -> bool {
        match text {
            None => true,
            Some(text) => row.entry.title.to_lowercase().contains(text),
        }
    }

    fn keeps_year(&self, row: &LibraryRow) -> bool {
        let Some(year) = row.entry.year else {
            // A title with no year is kept only when no bound was set.
            return self.year_from.is_none() && self.year_to.is_none();
        };
        self.year_from.is_none_or(|from| year >= from) && self.year_to.is_none_or(|to| year <= to)
    }

    fn keeps_rating(&self, row: &LibraryRow) -> bool {
        let Some(rating) = row.entry.rating else {
            return self.rating_min.is_none() && self.rating_max.is_none();
        };
        self.rating_min.is_none_or(|min| rating >= min)
            && self.rating_max.is_none_or(|max| rating <= max)
    }

    fn keeps_genres(&self, row: &LibraryRow) -> bool {
        self.genres.iter().all(|wanted| {
            row.entry
                .genres
                .iter()
                .any(|have| have.eq_ignore_ascii_case(wanted))
        })
    }

    fn keeps_status(&self, row: &LibraryRow) -> bool {
        let entry = &row.entry;
        let complete = match (entry.total_episode_count, entry.episode_file_count) {
            (Some(total), Some(have)) => total > 0 && have >= total,
            _ => entry.has_file,
        };
        match self.status {
            StatusFilter::All => true,
            StatusFilter::Continuing => match entry.status.as_deref() {
                Some(status) => status.eq_ignore_ascii_case("continuing"),
                None => entry.has_file,
            },
            StatusFilter::Ended => match entry.status.as_deref() {
                Some(status) => status.eq_ignore_ascii_case("ended"),
                None => !entry.has_file,
            },
            StatusFilter::Missing => !complete,
            StatusFilter::Complete => complete,
            StatusFilter::Monitored => entry.monitored,
        }
    }

    fn sort_rows(&self, rows: &mut [LibraryRow]) {
        let descending = self.dir == SortDir::Desc;
        rows.sort_by(|a, b| {
            let ordering = match self.sort {
                ListSort::Title => a
                    .entry
                    .title
                    .to_lowercase()
                    .cmp(&b.entry.title.to_lowercase()),
                ListSort::Year => a.entry.year.cmp(&b.entry.year),
                ListSort::Size => a.entry.size_on_disk.cmp(&b.entry.size_on_disk),
                ListSort::Missing => missing_count(&a.entry).cmp(&missing_count(&b.entry)),
            };
            let ordering = if descending {
                ordering.reverse()
            } else {
                ordering
            };
            // Deterministic tie-break, so equal keys never reorder between loads.
            ordering.then_with(|| a.entry.title.cmp(&b.entry.title))
        });
    }
}

/// How many episodes a series is missing. A movie is missing 1 or 0.
fn missing_count(entry: &LibraryEntry) -> u32 {
    match (entry.total_episode_count, entry.episode_file_count) {
        (Some(total), Some(have)) => total.saturating_sub(have),
        _ => u32::from(!entry.has_file),
    }
}

/// Reads the library through the managers and marks what Flasharr is fetching.
pub struct LibraryService {
    libraries: Vec<Arc<dyn LibraryManager>>,
    acquisitions: Arc<dyn AcquisitionRepo>,
    clock: Arc<dyn crate::ports::Clock>,
    cache: Mutex<Cache>,
    registry: Option<Arc<crate::app::registry::Registry>>,
}

/// The cached lists, one per manager and kind, with the moment and TTL they expire.
#[derive(Default)]
struct Cache {
    lists: HashMap<(LibraryKind, bool), (Instant, std::time::Duration, Vec<LibraryEntry>)>,
}

impl LibraryService {
    pub fn new(parts: LibraryParts) -> Self {
        Self {
            libraries: parts.libraries,
            acquisitions: parts.acquisitions,
            clock: parts.clock,
            cache: Mutex::new(Cache::default()),
            registry: None,
        }
    }

    /// Reads enabled plugin instances for each call; an instance configured
    /// after boot shows up in the next request (`adr/0007`).
    pub fn with_registry(mut self, registry: Arc<crate::app::registry::Registry>) -> Self {
        self.registry = Some(registry);
        self
    }

    /// Every manager: the wired ones plus every live registry instance.
    fn managers(&self) -> Vec<Arc<dyn LibraryManager>> {
        let mut managers = self.libraries.clone();
        if let Some(registry) = &self.registry {
            managers.extend(registry.library_managers());
        }
        managers
    }

    /// The kinds this build can show. The capabilities list uses it.
    pub fn available(&self) -> Vec<LibraryKind> {
        self.managers()
            .iter()
            .map(|library| library.kind())
            .collect()
    }

    /// The whole library of one kind, with in-flight acquisitions marked.
    ///
    /// When `query` is `None` the list is unsorted and unfiltered, which is
    /// what M5-5's callers asked for. `Some` applies the filter and sort the
    /// library page needs (M7-6).
    pub async fn list(
        &self,
        kind: ListKind,
        query: Option<&ListQuery>,
    ) -> Result<Vec<LibraryRow>, CoreError> {
        let (library, wanted) = match kind {
            ListKind::Movies => (self.manager(LibraryKind::Radarr)?, LibraryKind::Radarr),
            ListKind::Series => (self.manager(LibraryKind::Sonarr)?, LibraryKind::Sonarr),
        };
        let entries = self.entries(library.as_ref(), wanted).await?;
        let rows = self.mark(entries).await?;
        match query {
            None => Ok(rows),
            Some(query) => Ok(query.apply(rows)),
        }
    }

    /// One movie by its library id.
    pub async fn movie(&self, library_id: i64) -> Result<LibraryRow, CoreError> {
        let library = self.manager(LibraryKind::Radarr)?;
        let entries = self.entries(library.as_ref(), LibraryKind::Radarr).await?;
        let entry = entries
            .into_iter()
            .find(|entry| entry.library_id == library_id)
            .ok_or_else(|| CoreError::not_found("There is no such movie in Radarr."))?;
        let rows = self.mark(vec![entry]).await?;
        rows.into_iter()
            .next()
            .ok_or_else(|| CoreError::not_found("There is no such movie in Radarr."))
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
        for library in &self.managers() {
            entries.extend(library.calendar(from, to).await?);
        }
        entries.sort_by(|a, b| a.air_date.cmp(&b.air_date).then(a.title.cmp(&b.title)));
        self.mark(entries).await
    }

    /// The manager for one kind, or a clear error when none is configured.
    fn manager(&self, kind: LibraryKind) -> Result<Arc<dyn LibraryManager>, CoreError> {
        self.managers()
            .into_iter()
            .find(|library| library.kind() == kind)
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
        let (at, ttl, entries) = cache.lists.get(&key)?;
        (!ttl.is_zero() && at.elapsed() < *ttl).then(|| entries.clone())
    }

    fn remember(
        &self,
        key: (LibraryKind, bool),
        ttl: std::time::Duration,
        entries: Vec<LibraryEntry>,
    ) {
        if let Ok(mut cache) = self.cache.lock() {
            if ttl.is_zero() {
                cache.lists.remove(&key);
            } else {
                cache.lists.insert(key, (Instant::now(), ttl, entries));
            }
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
            batch: None,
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

    /// Drops every cached list so the next read asks the managers again.
    ///
    /// `POST /api/library/sync` calls this before forcing a full read; a
    /// stale list after a title changed in Sonarr/Radarr is a visible defect.
    pub fn invalidate(&self) {
        if let Ok(mut cache) = self.cache.lock() {
            cache.lists.clear();
        }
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
