//! Fakes for metadata providers, library managers and health checks.

use async_trait::async_trait;

use crate::{
    domain::time::Timestamp,
    domain::{
        media::{ExternalIds, MediaKind, MediaRef},
        CoreError,
    },
    ports::{
        DiscoverQuery, ImportStatus, ImportTicket, LibraryEntry, LibraryEpisode, LibraryItem,
        LibraryKind, LibraryManager, MediaDetails, MediaSummary, MetadataProvider, Page,
        PlacedFiles, ProviderHealth, ProviderStatus,
    },
};

use super::script::{Recorder, Script};

/// A metadata provider. Unscripted: `details` is `NotFound`, `discover` returns
/// an empty page, `resolve_ids` returns the ids it was given.
#[derive(Default)]
pub struct FakeMetadataProvider {
    pub details: Script<Result<MediaDetails, CoreError>>,
    pub pages: Script<Result<Page<MediaSummary>, CoreError>>,
    pub resolved: Script<Result<ExternalIds, CoreError>>,
    pub details_calls: Recorder<MediaRef>,
    pub discover_calls: Recorder<DiscoverQuery>,
    pub resolve_calls: Recorder<(MediaKind, ExternalIds)>,
}

impl FakeMetadataProvider {
    pub fn new() -> Self {
        Self::default()
    }
}

#[async_trait]
impl MetadataProvider for FakeMetadataProvider {
    async fn details(&self, media: &MediaRef) -> Result<MediaDetails, CoreError> {
        self.details_calls.record(media.clone());
        self.details
            .next()
            .unwrap_or_else(|| Err(CoreError::not_found("fake: no details scripted")))
    }

    async fn discover(&self, query: &DiscoverQuery) -> Result<Page<MediaSummary>, CoreError> {
        self.discover_calls.record(query.clone());
        self.pages.next().unwrap_or_else(|| {
            Ok(Page {
                items: Vec::new(),
                page: query.page,
                total_pages: 0,
            })
        })
    }

    async fn resolve_ids(
        &self,
        kind: MediaKind,
        ids: &ExternalIds,
    ) -> Result<ExternalIds, CoreError> {
        self.resolve_calls.record((kind, ids.clone()));
        self.resolved.next().unwrap_or_else(|| Ok(ids.clone()))
    }
}

/// A library manager. Unscripted: `lookup` answers "not in the library",
/// `request_import` returns a ticket named after the acquisition, and
/// `import_status` is `Pending`.
pub struct FakeLibraryManager {
    kind: LibraryKind,
    /// What `all` answers; unset means an empty library.
    pub entries: Script<Result<Vec<LibraryEntry>, CoreError>>,
    /// What `episodes` answers; unset means the series has none.
    pub episode_list: Script<Result<Vec<LibraryEpisode>, CoreError>>,
    /// What `calendar` answers; unset means nothing airs.
    pub calendar_items: Script<Result<Vec<LibraryEntry>, CoreError>>,
    /// The TTL `cache_ttl` reports.
    pub ttl: std::time::Duration,
    pub lookups: Script<Result<Option<LibraryItem>, CoreError>>,
    pub imports: Script<Result<ImportTicket, CoreError>>,
    pub statuses: Script<Result<ImportStatus, CoreError>>,
    pub lookup_calls: Recorder<MediaRef>,
    pub import_calls: Recorder<PlacedFiles>,
    pub status_calls: Recorder<ImportTicket>,
    pub all_calls: Recorder<LibraryKind>,
    pub episode_calls: Recorder<i64>,
    pub calendar_calls: Recorder<(Timestamp, Timestamp)>,
}

impl FakeLibraryManager {
    pub fn new(kind: LibraryKind) -> Self {
        Self {
            kind,
            entries: Script::new(),
            episode_list: Script::new(),
            calendar_items: Script::new(),
            ttl: std::time::Duration::from_secs(60),
            lookups: Script::new(),
            imports: Script::new(),
            statuses: Script::new(),
            lookup_calls: Recorder::new(),
            import_calls: Recorder::new(),
            status_calls: Recorder::new(),
            all_calls: Recorder::new(),
            episode_calls: Recorder::new(),
            calendar_calls: Recorder::new(),
        }
    }
}

#[async_trait]
impl LibraryManager for FakeLibraryManager {
    fn kind(&self) -> LibraryKind {
        self.kind
    }

    async fn lookup(&self, media: &MediaRef) -> Result<Option<LibraryItem>, CoreError> {
        self.lookup_calls.record(media.clone());
        self.lookups.next().unwrap_or(Ok(None))
    }

    async fn request_import(&self, placed: &PlacedFiles) -> Result<ImportTicket, CoreError> {
        self.import_calls.record(placed.clone());
        let default = || Ok(ImportTicket(format!("ticket-{}", placed.acquisition)));
        self.imports.next().unwrap_or_else(default)
    }

    async fn import_status(&self, ticket: &ImportTicket) -> Result<ImportStatus, CoreError> {
        self.status_calls.record(ticket.clone());
        self.statuses.next().unwrap_or(Ok(ImportStatus::Pending))
    }

    async fn all(&self, kind: LibraryKind) -> Result<Vec<LibraryEntry>, CoreError> {
        self.all_calls.record(kind);
        if kind != self.kind {
            return Err(CoreError::invalid(
                "the library manager was asked for the wrong kind",
            ));
        }
        self.entries.next().unwrap_or_else(|| Ok(Vec::new()))
    }

    async fn episodes(&self, library_id: i64) -> Result<Vec<LibraryEpisode>, CoreError> {
        self.episode_calls.record(library_id);
        self.episode_list.next().unwrap_or_else(|| Ok(Vec::new()))
    }

    async fn calendar(
        &self,
        from: Timestamp,
        to: Timestamp,
    ) -> Result<Vec<LibraryEntry>, CoreError> {
        self.calendar_calls.record((from, to));
        self.calendar_items.next().unwrap_or_else(|| Ok(Vec::new()))
    }

    fn cache_ttl(&self) -> std::time::Duration {
        self.ttl
    }
}

/// A health check. Unscripted checks are healthy.
#[derive(Default)]
pub struct FakeProviderHealth {
    pub statuses: Script<ProviderStatus>,
    pub calls: Recorder<()>,
}

impl FakeProviderHealth {
    pub fn new() -> Self {
        Self::default()
    }
}

#[async_trait]
impl ProviderHealth for FakeProviderHealth {
    async fn check(&self) -> ProviderStatus {
        self.calls.record(());
        self.statuses.next().unwrap_or_else(|| ProviderStatus {
            healthy: true,
            message: "ok".into(),
            latency_ms: Some(1),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{ids::AcquisitionId, media::Target, ErrorClass};

    fn movie() -> MediaRef {
        let ids = ExternalIds {
            tmdb: Some(27205),
            tvdb: None,
            imdb: None,
        };
        MediaRef {
            kind: MediaKind::Movie,
            ids,
            title: "Inception".into(),
            year: Some(2010),
        }
    }

    #[tokio::test]
    async fn metadata_defaults_and_scripts() {
        let provider = FakeMetadataProvider::new();
        let error = provider.details(&movie()).await.unwrap_err();
        assert_eq!(error.class(), &ErrorClass::NotFound);

        let query = DiscoverQuery {
            kind: MediaKind::Movie,
            list: "trending".into(),
            genre_ids: Vec::new(),
            year: None,
            query: None,
            page: 3,
        };
        assert_eq!(provider.discover(&query).await.unwrap().page, 3);

        let ids = movie().ids;
        assert_eq!(
            provider.resolve_ids(MediaKind::Movie, &ids).await.unwrap(),
            ids
        );
        let richer = ExternalIds {
            imdb: Some("tt1375666".into()),
            ..ids.clone()
        };
        provider.resolved.push(Ok(richer.clone()));
        assert_eq!(
            provider.resolve_ids(MediaKind::Movie, &ids).await.unwrap(),
            richer
        );

        assert_eq!(provider.details_calls.count(), 1);
        assert_eq!(provider.discover_calls.last().unwrap(), query);
        assert_eq!(provider.resolve_calls.count(), 2);
    }

    #[tokio::test]
    async fn library_manager_defaults_and_scripts() {
        let library = FakeLibraryManager::new(LibraryKind::Radarr);
        assert_eq!(library.kind(), LibraryKind::Radarr);
        assert_eq!(library.lookup(&movie()).await.unwrap(), None);
        library.lookups.push(Err(CoreError::transient("timeout")));
        assert!(
            library.lookup(&movie()).await.is_err(),
            "a failure is an error, never None"
        );

        let placed = PlacedFiles {
            acquisition: AcquisitionId::new("a1").unwrap(),
            media: movie(),
            target: Target::Movie,
            paths: vec!["/movies/Inception (2010)/Inception.mkv".into()],
        };
        let ticket = library.request_import(&placed).await.unwrap();
        assert_eq!(ticket, ImportTicket("ticket-a1".into()));
        assert_eq!(
            library.import_status(&ticket).await.unwrap(),
            ImportStatus::Pending
        );
        library.statuses.push(Ok(ImportStatus::Imported));
        assert_eq!(
            library.import_status(&ticket).await.unwrap(),
            ImportStatus::Imported
        );
        assert_eq!(library.import_calls.last().unwrap(), placed);
        assert_eq!(library.status_calls.count(), 2);
    }

    #[tokio::test]
    async fn health_defaults_to_healthy_and_scripts_failures() {
        let health = FakeProviderHealth::new();
        assert!(health.check().await.healthy);
        health.statuses.push(ProviderStatus {
            healthy: false,
            message: "wrong password".into(),
            latency_ms: None,
        });
        assert!(!health.check().await.healthy);
        assert_eq!(health.calls.count(), 2);
    }
}
