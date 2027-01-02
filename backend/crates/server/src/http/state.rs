//! State shared by every handler.
//!
//! Later tasks add their services here (settings, auth, plugins) and construct
//! them in `bootstrap/wiring.rs`.

use std::sync::Arc;

use flasharr_core::app::acquisition::AcquisitionService;
use flasharr_core::app::auth::AuthService;
use flasharr_core::app::registry::Registry;
use flasharr_core::app::search::SearchService;
use flasharr_core::app::settings::SettingsService;
use flasharr_core::app::{events::EventBus, plugins::HealthMonitor, plugins::PluginService};

pub use super::routes::subtitles::SubtitleServices;
use super::{
    auth_layer::SessionValidator,
    client::ClientOptions,
    error::{ApiError, ErrorCode},
    proxy_auth::ProxyAuthConfig,
    routes::{catalog::CatalogServices, searches::SearchRuns},
    ws::WsSettings,
};
use crate::bootstrap::{log_buffer::LogBuffer, tasks::TaskSupervisor};

/// Events kept per topic for clients that reconnect.
pub const EVENT_RING_CAPACITY: usize = 256;
/// Events the live channel holds before a slow WebSocket starts missing them.
pub const EVENT_CHANNEL_CAPACITY: usize = 1024;

/// Settings, plugin instances and their health (tasks M1-4 and M1-12).
pub struct ConfigServices {
    pub settings: Arc<SettingsService>,
    pub plugins: Arc<PluginService>,
    pub health: Arc<HealthMonitor>,
    pub secrets: Arc<dyn flasharr_core::ports::SecretStore>,
    /// The same bus as [`AppState::events`]; wiring passes one bus to both.
    pub bus: Arc<EventBus>,
    /// The live plugin instances, for services that look up a port by id.
    pub registry: Arc<Registry>,
}

/// Cheap to clone: every field is shared.
#[derive(Clone)]
pub struct AppState {
    /// Checks session cookies.
    pub sessions: Arc<dyn SessionValidator>,
    /// Feature names this build offers, for `GET /api/capabilities`.
    pub capabilities: Arc<Vec<String>>,
    /// The event bus behind `GET /api/ws`.
    pub events: Arc<EventBus>,
    /// Starts WebSocket sessions so shutdown can close them.
    pub tasks: TaskSupervisor,
    /// Timings and allowed origins of the WebSocket feed.
    pub ws: Arc<WsSettings>,
    /// Settings and plugins. `None` only in tests that do not need them.
    pub config: Option<Arc<ConfigServices>>,
    /// Users, sessions and the API key. `None` only in tests that do not need it.
    pub auth: Option<Arc<AuthService>>,
    /// Trusted proxies and cookie security.
    pub client_options: Arc<ClientOptions>,
    /// M10 trusted reverse-proxy / Authelia SSO configuration (`ADR-0015`).
    pub proxy_auth: Arc<ProxyAuthConfig>,
    /// The acquisition pipeline. `None` only in tests that do not need it.
    pub acquisitions: Option<Arc<AcquisitionService>>,
    /// Placement engine shared with the acquisition supervisor for read-only conflict evaluation.
    pub placement: Option<Arc<flasharr_core::app::import::Placement>>,
    /// The catalog index, its folder sources and the sync service.
    /// `None` only in tests that do not need it.
    pub catalog: Option<Arc<CatalogServices>>,
    /// The search sessions and their fan-outs. `None` only in tests that do not
    /// need it.
    pub searches: Option<Arc<SearchService>>,
    /// S2S Get-Source & Materialize service (ADR-0021).
    pub sources: Option<Arc<flasharr_core::app::sources::SourceLookupService>>,
    /// The running searches and the topics the sockets watch.
    pub search_runs: Arc<SearchRuns>,
    /// The library service: what embedded Radarr-lite and Sonarr-lite hold,
    /// marked with in-flight acquisitions. `None` only in tests that do not need it.
    pub library: Option<Arc<flasharr_core::app::library::LibraryService>>,
    /// Built-in zero-config library managers (`Radarr` + `Sonarr`).
    pub library_managers: Arc<Vec<Arc<dyn flasharr_core::ports::LibraryManager>>>,
    /// Serializes manual grab lookup/add without changing existing title settings.
    pub(crate) manual_grab_library_lock: Arc<tokio::sync::Mutex<()>>,
    /// Built-in zero-config library admins (`Radarr` + `Sonarr`).
    pub library_admins: Arc<Vec<Arc<dyn flasharr_core::ports::LibraryAdmin>>>,
    /// The discovery service: browse media with library state. `None` only in
    /// tests that do not need it.
    pub discovery: Option<Arc<flasharr_core::app::discovery::DiscoveryService>>,
    /// Embedded Bazarr-lite subtitle catalog, sidecar writer, and provider fallback.
    /// `None` only in tests that do not need it.
    pub subtitles: Option<Arc<SubtitleServices>>,
    /// Dubarr V2 BFF application service. `None` only in minimal unit tests.
    pub dubbing: Option<Arc<flasharr_core::app::dubbing::DubbingService>>,
    /// In-memory server log ring buffer served by `GET /api/system/logs`.
    pub log_buffer: Arc<LogBuffer>,
    /// Direct handle to the SQLite store (`None` in unit tests without a DB).
    pub store: Option<flasharr_store::Store>,
    /// Embedded Radarr-lite / Sonarr-lite / Bazarr-lite SQLite catalog repository.
    pub embedded_library: Option<Arc<flasharr_store::SqliteEmbeddedLibraryRepo>>,
    /// Embedded HTTP & BitTorrent download engine (`None` in minimal router tests).
    pub engine: Option<Arc<flasharr_engine::Engine>>,
    /// Instance secret key for scoped read-only HMAC feeds (`calendar.ics`).
    pub secret_key: Option<flasharr_store::SecretKey>,
    /// Resolved `FLASHARR_APPDATA_DIR` path for System Doctor SQLite mount inspection.
    pub appdata_dir: Option<std::path::PathBuf>,
}

impl AppState {
    /// State with the given session validator and feature list, a new event bus,
    /// its own task supervisor and the default WebSocket settings.
    pub fn new(sessions: Arc<dyn SessionValidator>, capabilities: Vec<String>) -> Self {
        Self {
            sessions,
            capabilities: Arc::new(capabilities),
            events: Arc::new(EventBus::new(EVENT_RING_CAPACITY, EVENT_CHANNEL_CAPACITY)),
            tasks: TaskSupervisor::new(),
            ws: Arc::new(WsSettings::default()),
            config: None,
            auth: None,
            client_options: Arc::new(ClientOptions::default()),
            proxy_auth: Arc::new(ProxyAuthConfig::default()),
            acquisitions: None,
            placement: None,
            catalog: None,
            searches: None,
            sources: None,
            search_runs: Arc::new(SearchRuns::default()),
            library: None,
            library_managers: Arc::new(Vec::new()),
            manual_grab_library_lock: Arc::new(tokio::sync::Mutex::new(())),
            library_admins: Arc::new(Vec::new()),
            discovery: None,
            subtitles: None,
            dubbing: None,
            log_buffer: Arc::clone(LogBuffer::global()),
            store: None,
            embedded_library: None,
            engine: None,
            secret_key: None,
            appdata_dir: None,
        }
    }

    /// Uses this event bus, shared with the services that publish to it.
    pub fn with_events(mut self, events: Arc<EventBus>) -> Self {
        self.events = events;
        self
    }

    /// Starts WebSocket sessions on this supervisor, the one the process shuts down.
    pub fn with_tasks(mut self, tasks: TaskSupervisor) -> Self {
        self.tasks = tasks;
        self
    }

    /// Uses these WebSocket settings.
    pub fn with_ws(mut self, ws: WsSettings) -> Self {
        self.ws = Arc::new(ws);
        self
    }

    /// The same state with settings and plugin services. Their event bus becomes
    /// the state's bus, so events they publish reach WebSocket clients.
    #[must_use]
    pub fn with_config(mut self, config: Arc<ConfigServices>) -> Self {
        self.events = Arc::clone(&config.bus);
        self.config = Some(config);
        self
    }

    /// The same state with the auth service and client options set.
    pub fn with_auth(mut self, auth: Arc<AuthService>, options: ClientOptions) -> Self {
        self.auth = Some(auth);
        self.client_options = Arc::new(options);
        self
    }

    /// Configures M10 trusted reverse-proxy / SSO header authentication (`ADR-0015`).
    #[must_use]
    pub fn with_proxy_auth(mut self, proxy_auth: ProxyAuthConfig) -> Self {
        self.proxy_auth = Arc::new(proxy_auth);
        self
    }

    /// The same state with the acquisition service.
    pub fn with_acquisitions(mut self, acquisitions: Arc<AcquisitionService>) -> Self {
        self.acquisitions = Some(acquisitions);
        self
    }

    /// The same state with the shared placement engine.
    pub fn with_placement(mut self, placement: Arc<flasharr_core::app::import::Placement>) -> Self {
        self.placement = Some(placement);
        self
    }

    /// The same state with the catalog services.
    pub fn with_catalog(mut self, catalog: Arc<CatalogServices>) -> Self {
        self.catalog = Some(catalog);
        self
    }

    /// The same state with the search service.
    pub fn with_searches(mut self, searches: Arc<SearchService>) -> Self {
        self.searches = Some(searches);
        self
    }

    /// Attaches the library service when this build has managers.
    pub fn with_library_if(
        self,
        library: Option<Arc<flasharr_core::app::library::LibraryService>>,
    ) -> Self {
        match library {
            Some(library) => self.with_library(library),
            None => self,
        }
    }

    /// Attaches the library service (M5-5).
    pub fn with_library(
        mut self,
        library: Arc<flasharr_core::app::library::LibraryService>,
    ) -> Self {
        self.library = Some(library);
        self
    }

    /// Attaches the built-in zero-config library managers (`Radarr` + `Sonarr`).
    #[must_use]
    pub fn with_library_managers(
        mut self,
        managers: Vec<Arc<dyn flasharr_core::ports::LibraryManager>>,
    ) -> Self {
        self.library_managers = Arc::new(managers);
        self
    }

    /// Attaches the built-in zero-config library admins (`Radarr` + `Sonarr`).
    #[must_use]
    pub fn with_library_admins(
        mut self,
        admins: Vec<Arc<dyn flasharr_core::ports::LibraryAdmin>>,
    ) -> Self {
        self.library_admins = Arc::new(admins);
        self
    }

    /// Attaches the discovery service (M7-1).
    pub fn with_discovery(
        mut self,
        discovery: Arc<flasharr_core::app::discovery::DiscoveryService>,
    ) -> Self {
        self.discovery = Some(discovery);
        self
    }

    /// Attaches the discovery service when this build has providers.
    pub fn with_discovery_if(
        self,
        discovery: Option<Arc<flasharr_core::app::discovery::DiscoveryService>>,
    ) -> Self {
        match discovery {
            Some(discovery) => self.with_discovery(discovery),
            None => self,
        }
    }

    /// Uses this log ring buffer instead of [`LogBuffer::global`].
    #[must_use]
    pub fn with_log_buffer(mut self, log_buffer: Arc<LogBuffer>) -> Self {
        self.log_buffer = log_buffer;
        self
    }

    /// Attaches the embedded Bazarr-lite subtitle services (`KR4.2`, `adr/0020`).
    #[must_use]
    pub fn with_subtitles(mut self, subtitles: Arc<SubtitleServices>) -> Self {
        self.subtitles = Some(subtitles);
        self
    }

    /// Attaches the Dubarr V2 BFF service.
    #[must_use]
    pub fn with_dubbing(
        mut self,
        dubbing: Arc<flasharr_core::app::dubbing::DubbingService>,
    ) -> Self {
        self.dubbing = Some(dubbing);
        self
    }

    /// Dubarr V2 BFF service, or `503 unavailable` if this build has none.
    pub fn dubbing(&self) -> Result<&Arc<flasharr_core::app::dubbing::DubbingService>, ApiError> {
        self.dubbing.as_ref().ok_or_else(|| {
            ApiError::new(
                ErrorCode::Unavailable,
                "Dubbing integration is not available in this build.",
            )
        })
    }

    /// Embedded Bazarr-lite subtitle services, or `503 unavailable` if this build has none.
    pub fn subtitles(&self) -> Result<&Arc<SubtitleServices>, ApiError> {
        self.subtitles.as_ref().ok_or_else(|| {
            ApiError::new(
                ErrorCode::Unavailable,
                "Subtitles are not available in this build.",
            )
        })
    }

    /// Attaches the SQLite store (and initializes [`Self::embedded_library`] if unset).
    #[must_use]
    pub fn with_store(mut self, store: flasharr_store::Store) -> Self {
        if self.embedded_library.is_none() {
            self.embedded_library = Some(Arc::new(flasharr_store::SqliteEmbeddedLibraryRepo::new(
                store.clone(),
            )));
        }
        self.store = Some(store);
        self
    }

    /// Attaches the embedded library SQLite repository (and populates [`Self::store`] if unset).
    #[must_use]
    pub fn with_embedded_library(
        mut self,
        repo: Arc<flasharr_store::SqliteEmbeddedLibraryRepo>,
    ) -> Self {
        if self.store.is_none() {
            self.store = Some(repo.store().clone());
        }
        self.embedded_library = Some(repo);
        self
    }

    /// Attaches the embedded download engine for live seeding telemetry & Doctor checks.
    #[must_use]
    pub fn with_engine(mut self, engine: Arc<flasharr_engine::Engine>) -> Self {
        self.engine = Some(engine);
        self
    }

    /// Attaches the instance [`flasharr_store::SecretKey`] for scoped read-only feed HMACs.
    #[must_use]
    pub fn with_secret_key(mut self, key: flasharr_store::SecretKey) -> Self {
        self.secret_key = Some(key);
        self
    }

    /// Attaches `FLASHARR_APPDATA_DIR` for System Doctor filesystem checks.
    #[must_use]
    pub fn with_appdata_dir(mut self, dir: std::path::PathBuf) -> Self {
        self.appdata_dir = Some(dir);
        self
    }

    /// The SQLite store, or `503 unavailable` when this state has none.
    pub fn store(&self) -> Result<&flasharr_store::Store, ApiError> {
        self.store.as_ref().ok_or_else(|| {
            ApiError::new(
                ErrorCode::Unavailable,
                "Database store is not available in this build.",
            )
        })
    }

    /// The embedded library repository, or `503 unavailable` when this state has none.
    pub fn embedded_library(
        &self,
    ) -> Result<&Arc<flasharr_store::SqliteEmbeddedLibraryRepo>, ApiError> {
        self.embedded_library.as_ref().ok_or_else(|| {
            ApiError::new(
                ErrorCode::Unavailable,
                "Embedded library catalog is not available in this build.",
            )
        })
    }

    /// The library service, or `503 unavailable` if this build has none.
    pub fn library(&self) -> Result<&Arc<flasharr_core::app::library::LibraryService>, ApiError> {
        self.library.as_ref().ok_or_else(|| {
            ApiError::new(
                ErrorCode::Unavailable,
                "The library is not available in this build.",
            )
        })
    }

    /// The discovery service, or `503 unavailable` if this build has none.
    pub fn discovery(
        &self,
    ) -> Result<&Arc<flasharr_core::app::discovery::DiscoveryService>, ApiError> {
        self.discovery.as_ref().ok_or_else(|| {
            ApiError::new(
                ErrorCode::Unavailable,
                "Discovery is not available in this build.",
            )
        })
    }

    /// Every available library manager: built-in embedded managers first, plus
    /// any live registry managers for kinds not already covered.
    pub fn all_library_managers(&self) -> Vec<Arc<dyn flasharr_core::ports::LibraryManager>> {
        let mut out: Vec<Arc<dyn flasharr_core::ports::LibraryManager>> =
            (*self.library_managers).clone();
        if let Some(config) = &self.config {
            for manager in config.registry.library_managers() {
                if !out.iter().any(|existing| existing.kind() == manager.kind()) {
                    out.push(manager);
                }
            }
        }
        out
    }

    /// Every available library admin: built-in embedded admins first, plus any
    /// live registry admins for kinds not already covered.
    pub fn all_library_admins(&self) -> Vec<Arc<dyn flasharr_core::ports::LibraryAdmin>> {
        let mut out: Vec<Arc<dyn flasharr_core::ports::LibraryAdmin>> =
            (*self.library_admins).clone();
        if let Some(config) = &self.config {
            for admin in config.registry.library_admins() {
                if !out.iter().any(|existing| existing.kind() == admin.kind()) {
                    out.push(admin);
                }
            }
        }
        out
    }

    /// The library manager for one kind, for the write routes (ADR 0013).
    ///
    /// `None` when this build has no instance of that kind; the caller turns
    /// that into a 503 naming the missing app.
    pub fn library_manager(
        &self,
        kind: flasharr_core::ports::LibraryKind,
    ) -> Option<Arc<dyn flasharr_core::ports::LibraryManager>> {
        self.all_library_managers()
            .into_iter()
            .find(|manager| manager.kind() == kind)
    }

    /// The library admin for one kind, for the instance-level routes.
    pub fn library_admin(
        &self,
        kind: flasharr_core::ports::LibraryKind,
    ) -> Option<Arc<dyn flasharr_core::ports::LibraryAdmin>> {
        self.all_library_admins()
            .into_iter()
            .find(|admin| admin.kind() == kind)
    }

    /// The settings and plugin services, or `503 unavailable` when this state
    /// was built without them.
    pub fn config(&self) -> Result<&ConfigServices, ApiError> {
        self.config.as_deref().ok_or_else(|| {
            ApiError::new(
                ErrorCode::Unavailable,
                "Settings are not available in this build.",
            )
        })
    }

    /// The acquisition service, or `503 unavailable` if this build has none.
    pub fn acquisitions(&self) -> Result<&Arc<AcquisitionService>, ApiError> {
        self.acquisitions.as_ref().ok_or_else(|| {
            ApiError::new(
                ErrorCode::Unavailable,
                "Downloads are not available in this build.",
            )
        })
    }

    /// The shared placement engine, or `503 unavailable` if this build has none.
    pub fn placement(&self) -> Result<&Arc<flasharr_core::app::import::Placement>, ApiError> {
        self.placement.as_ref().ok_or_else(|| {
            ApiError::new(
                ErrorCode::Unavailable,
                "Placement evaluation is not available in this build.",
            )
        })
    }

    /// The auth service, or `503 unavailable` if this build has none.
    pub fn auth(&self) -> Result<&Arc<AuthService>, ApiError> {
        self.auth
            .as_ref()
            .ok_or_else(|| ApiError::new(ErrorCode::Unavailable, "Login is not available."))
    }

    /// The search service, or `503 unavailable` if this build has none.
    /// Uses this S2S source lookup & materialize service.
    pub fn with_sources(
        mut self,
        sources: Arc<flasharr_core::app::sources::SourceLookupService>,
    ) -> Self {
        self.sources = Some(sources);
        self
    }

    pub fn searches(&self) -> Result<&Arc<SearchService>, ApiError> {
        self.searches.as_ref().ok_or_else(|| {
            ApiError::new(
                ErrorCode::Unavailable,
                "Search is not available in this build.",
            )
        })
    }
}
