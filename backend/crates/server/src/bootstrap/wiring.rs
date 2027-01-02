//! The composition root: builds every service and adapter and hands them to the
//! HTTP layer. Later tasks construct their services here; a new plugin adds one
//! registration line in [`plugin_descriptors`].

use std::{
    path::Path,
    sync::{Arc, OnceLock, Weak},
    time::Duration,
};

use async_trait::async_trait;
use axum::Router;
use flasharr_core::{
    app::{
        acquisition::{
            AcquisitionService, PipelineConfig, PipelineParts, RegistryProviders, Supervisor,
            TorrentLocatorResolver,
        },
        auth::{AuthPorts, AuthService, SessionPolicy},
        embedded_arr::{
            DiskSpaceProbe, EmbeddedAutomationTrigger, EmbeddedLibraryManager,
            store_port::EmbeddedCatalogStore,
        },
        events::EventBus,
        import::Placement,
        plugins::{HealthMonitor, PluginDescriptor, PluginService, PluginServiceParts},
        registry::Registry,
        settings::{
            DubbingSettings, LibrarySettings, OutsideListsSettings, SettingsSection,
            SettingsService,
        },
    },
    domain::{
        CoreError,
        event::DomainEvent,
        ids::{ClientId, ProviderId},
        locator::{Locator, SensitiveUrl, TorrentSource, locator_from_torrent_bytes},
        media::{ExternalIds, MediaKind, MediaRef},
    },
    ports::{
        AcquisitionRepo, Clock, DiscoverQuery, DownloadClient, FileOps, LibraryAdmin, LibraryKind,
        LibraryManager, LinkResolver, MediaDetails, MediaSummary, MetadataProvider, Page,
        PluginInstanceRepo, SeasonDetails, SecretStore, subtitles::SubtitleCatalogStore,
    },
};
use flasharr_engine::{DownloadSettings, Engine, EngineConfig, ResolverLookup, follow_settings};
use flasharr_providers::{
    fshare::folders::sync::SyncService,
    http_host::{HttpHostResolver, STREAM_PROVIDER_ID, StreamResolver},
    prowlarr::resolver::{
        EXTENSION_KEY as PROWLARR_RESOLVER_KEY, ProwlarrResolver, ResolvedProwlarrRef,
    },
    stremio::library::EpisodeLibrary,
};
use flasharr_store::{
    SecretKey, SqliteAcquisitionRepo, SqliteCatalogIndex, SqliteCatalogSourceRepo,
    SqliteEmbeddedLibraryRepo, SqliteMetadataCache, SqlitePluginInstanceRepo, SqliteSecretStore,
    SqliteSessionRepo, SqliteSettingsRepo, SqliteUserRepo, Store,
    embedded_library::CatalogMediaKind,
};
use tokio_util::sync::CancellationToken;

use super::{
    demo_plugin,
    embedded_arr_wiring::{
        EmbeddedSchedulerDeps, SchedulerAutomationBridge, start_embedded_scheduler,
    },
    system::{RandomIds, SystemClock},
    tasks::TaskSupervisor,
};
use crate::{
    config::ServerConfig,
    http::{
        self, RouterOptions,
        auth_adapters::AuthSessions,
        client::ClientOptions,
        routes::{
            catalog::{self, CatalogServices, CatalogSyncListener},
            subtitles::SubtitleServices,
        },
        state::{AppState, ConfigServices, EVENT_CHANNEL_CAPACITY, EVENT_RING_CAPACITY},
        ws::WsSettings,
    },
    infra::{RealFileOps, SettingsPlacementConfig},
};

/// How often every plugin instance's health is checked. A constant for M1; it
/// becomes a setting when a slice needs it tuned.
pub const HEALTH_INTERVAL: Duration = Duration::from_secs(60);

/// Everything the process runs.
pub struct App {
    pub router: Router,
    pub supervisor: TaskSupervisor,
}

struct EmbeddedLibraries {
    repo: Arc<SqliteEmbeddedLibraryRepo>,
    movies: Arc<EmbeddedLibraryManager>,
    series: Arc<EmbeddedLibraryManager>,
}

impl EmbeddedLibraries {
    fn managers(&self) -> Vec<Arc<dyn LibraryManager>> {
        vec![
            Arc::clone(&self.movies) as Arc<dyn LibraryManager>,
            Arc::clone(&self.series) as Arc<dyn LibraryManager>,
        ]
    }

    fn admins(&self) -> Vec<Arc<dyn LibraryAdmin>> {
        vec![
            Arc::clone(&self.movies) as Arc<dyn LibraryAdmin>,
            Arc::clone(&self.series) as Arc<dyn LibraryAdmin>,
        ]
    }
}

/// Bridges [`EmbeddedLibraryManager`] onto live [`Registry`] metadata providers
/// (`TMDB`, `TVDB`) via a `Weak` reference so instances configured after boot
/// enrich titles immediately without reference cycles.
#[derive(Default)]
struct RegistryMetadataBridge {
    registry: OnceLock<Weak<Registry>>,
}

impl RegistryMetadataBridge {
    fn bind(&self, registry: &Arc<Registry>) {
        let _ = self.registry.set(Arc::downgrade(registry));
    }

    fn providers(&self) -> Vec<Arc<dyn MetadataProvider>> {
        self.registry
            .get()
            .and_then(Weak::upgrade)
            .map(|reg| reg.metadata_providers())
            .unwrap_or_default()
    }
}

#[async_trait]
impl MetadataProvider for RegistryMetadataBridge {
    async fn details(&self, media: &MediaRef) -> Result<MediaDetails, CoreError> {
        let mut last_err = None;
        for provider in self.providers() {
            match provider.details(media).await {
                Ok(details) => return Ok(details),
                Err(err) => last_err = Some(err),
            }
        }
        Err(last_err
            .unwrap_or_else(|| CoreError::unavailable("No metadata provider is configured.")))
    }

    async fn discover(&self, query: &DiscoverQuery) -> Result<Page<MediaSummary>, CoreError> {
        let mut last_err = None;
        for provider in self.providers() {
            match provider.discover(query).await {
                Ok(page) => return Ok(page),
                Err(err) => last_err = Some(err),
            }
        }
        Err(last_err
            .unwrap_or_else(|| CoreError::unavailable("No metadata provider is configured.")))
    }

    async fn resolve_ids(
        &self,
        kind: MediaKind,
        ids: &ExternalIds,
    ) -> Result<ExternalIds, CoreError> {
        let mut merged = ids.clone();
        for provider in self.providers() {
            if let Ok(resolved) = provider.resolve_ids(kind, &merged).await {
                if merged.tmdb.is_none() {
                    merged.tmdb = resolved.tmdb;
                }
                if merged.tvdb.is_none() {
                    merged.tvdb = resolved.tvdb;
                }
                if merged.imdb.is_none() {
                    merged.imdb = resolved.imdb;
                }
            }
        }
        Ok(merged)
    }

    async fn season_details(
        &self,
        media: &MediaRef,
        season: u32,
    ) -> Result<SeasonDetails, CoreError> {
        let mut last_err = None;
        for provider in self.providers() {
            match provider.season_details(media, season).await {
                Ok(season_info) => return Ok(season_info),
                Err(err) => last_err = Some(err),
            }
        }
        Err(last_err
            .unwrap_or_else(|| CoreError::unavailable("No metadata provider is configured.")))
    }

    async fn trailer(
        &self,
        media: &MediaRef,
    ) -> Result<Option<flasharr_core::ports::TrailerVideo>, CoreError> {
        for provider in self.providers() {
            if let Ok(Some(video)) = provider.trailer(media).await {
                return Ok(Some(video));
            }
        }
        Ok(None)
    }
}

struct RealDiskSpaceProbe;

impl DiskSpaceProbe for RealDiskSpaceProbe {
    fn probe(&self, path: &Path) -> Result<(i64, i64), CoreError> {
        let info = crate::http::routes::system_logs::inspect_root_for_doctor(
            "root",
            "Library Root",
            &path.to_string_lossy(),
        );
        let free = i64::try_from(info.available_bytes).unwrap_or(i64::MAX);
        let total = i64::try_from(info.total_bytes).unwrap_or(i64::MAX);
        Ok((free, total))
    }
}

fn build_embedded_libraries(
    store: &Store,
    acquisitions: Arc<dyn AcquisitionRepo>,
    metadata: Arc<RegistryMetadataBridge>,
    automation: Arc<SchedulerAutomationBridge>,
    bus: Arc<EventBus>,
) -> EmbeddedLibraries {
    let repo = Arc::new(SqliteEmbeddedLibraryRepo::new(store.clone()));
    let catalog_store = Arc::clone(&repo) as Arc<dyn EmbeddedCatalogStore>;
    let subtitle_store = Arc::clone(&repo) as Arc<dyn SubtitleCatalogStore>;
    let files: Arc<dyn FileOps> = Arc::new(RealFileOps);
    let clock: Arc<dyn Clock> = Arc::new(SystemClock);
    let disk_probe: Arc<dyn DiskSpaceProbe> = Arc::new(RealDiskSpaceProbe);
    let meta = metadata as Arc<dyn MetadataProvider>;
    let auto = automation as Arc<dyn EmbeddedAutomationTrigger>;

    let movies = Arc::new(
        EmbeddedLibraryManager::new(
            LibraryKind::Radarr,
            Arc::clone(&catalog_store),
            Arc::clone(&files),
        )
        .with_subtitle_store(Arc::clone(&subtitle_store))
        .with_clock(Arc::clone(&clock))
        .with_event_bus(Arc::clone(&bus))
        .with_disk_probe(Arc::clone(&disk_probe))
        .with_acquisitions(Arc::clone(&acquisitions))
        .with_metadata(Arc::clone(&meta))
        .with_automation(Arc::clone(&auto)),
    );
    let series = Arc::new(
        EmbeddedLibraryManager::new(LibraryKind::Sonarr, catalog_store, files)
            .with_subtitle_store(subtitle_store)
            .with_clock(clock)
            .with_event_bus(bus)
            .with_disk_probe(disk_probe)
            .with_acquisitions(acquisitions)
            .with_metadata(meta)
            .with_automation(auto),
    );
    EmbeddedLibraries {
        repo,
        movies,
        series,
    }
}

async fn seed_root_folders(repo: &SqliteEmbeddedLibraryRepo, settings: &LibrarySettings) {
    let movies_root = settings.movies_root.trim();
    if !movies_root.is_empty() {
        if let Err(error) = repo
            .add_root_folder(CatalogMediaKind::Movie, movies_root)
            .await
        {
            tracing::warn!(%error, path = movies_root, "could not auto-seed movies root folder");
        }
    }
    let series_root = settings.series_root.trim();
    if !series_root.is_empty() {
        if let Err(error) = repo
            .add_root_folder(CatalogMediaKind::Series, series_root)
            .await
        {
            tracing::warn!(%error, path = series_root, "could not auto-seed series root folder");
        }
    }
}

async fn follow_library_roots(
    repo: Arc<SqliteEmbeddedLibraryRepo>,
    settings: Arc<SettingsService>,
    bus: Arc<EventBus>,
    token: CancellationToken,
) {
    let mut rx = bus.receiver();
    loop {
        tokio::select! {
            () = token.cancelled() => return,
            received = rx.recv() => match received {
                Ok(envelope) => {
                    if matches!(
                        &envelope.event,
                        DomainEvent::SettingsChanged { section } if section == LibrarySettings::NAME
                    ) {
                        if let Ok(current) = settings.get::<LibrarySettings>().await {
                            seed_root_folders(&repo, &current).await;
                        }
                    }
                }
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                    if let Ok(current) = settings.get::<LibrarySettings>().await {
                        seed_root_folders(&repo, &current).await;
                    }
                }
                Err(tokio::sync::broadcast::error::RecvError::Closed) => return,
            }
        }
    }
}

/// Builds the application from its configuration: opens the database in the
/// data directory once, loads the secret key, builds the services and starts the
/// background tasks.
pub async fn build(config: &ServerConfig) -> Result<App, CoreError> {
    let supervisor = TaskSupervisor::new();
    let store = Store::open(&config.data_dir).await?;
    let key = SecretKey::load(&config.data_dir)?;
    let acq_repo: Arc<dyn AcquisitionRepo> = Arc::new(SqliteAcquisitionRepo::new(store.clone()));
    let meta_bridge = Arc::new(RegistryMetadataBridge::default());
    let auto_bridge = Arc::new(SchedulerAutomationBridge::default());
    let bus = Arc::new(EventBus::new(EVENT_RING_CAPACITY, EVENT_CHANNEL_CAPACITY));
    let embedded = build_embedded_libraries(
        &store,
        Arc::clone(&acq_repo),
        Arc::clone(&meta_bridge),
        Arc::clone(&auto_bridge),
        Arc::clone(&bus),
    );
    let services = Arc::new(
        config_services_with_episode_library(
            store.clone(),
            key.clone(),
            demo_enabled(),
            Some(bus),
            Some(Arc::clone(&embedded.series) as Arc<dyn EpisodeLibrary>),
        )
        .await?,
    );
    meta_bridge.bind(&services.registry);
    if let Ok(lib_settings) = services.settings.get::<LibrarySettings>().await {
        seed_root_folders(&embedded.repo, &lib_settings).await;
    }

    start_health_checks(&supervisor, Arc::clone(&services.health));
    super::qbit_tasks::start(
        &supervisor,
        Arc::clone(&services.registry),
        Arc::clone(&services.bus),
    );
    let direct_http: Arc<dyn LinkResolver> = Arc::new(HttpHostResolver::direct_default());
    let registry_for_stream = Arc::clone(&services.registry);
    let stream_resolver: Arc<dyn LinkResolver> = Arc::new(StreamResolver::new(
        ProviderId::new(STREAM_PROVIDER_ID)?,
        Arc::new(move || registry_for_stream.search_sources()),
    ));
    let fallback_resolvers = vec![Arc::clone(&direct_http), Arc::clone(&stream_resolver)];
    let engine = start_engine(
        &supervisor,
        &services,
        Arc::clone(&embedded.repo),
        fallback_resolvers.clone(),
        config.bt_listen_port,
    )
    .await?;
    engine.set_acquisitions(Arc::clone(&acq_repo));
    let built_in_managers = embedded.managers();
    let (acquisitions, placement) = start_acquisitions(
        &supervisor,
        Arc::clone(&acq_repo),
        &services,
        Arc::clone(&engine),
        built_in_managers.clone(),
        Arc::clone(&embedded.repo) as Arc<dyn EmbeddedCatalogStore>,
        fallback_resolvers,
    );
    let auth = Arc::new(build_auth(&store, key.clone()));
    let client_options = ClientOptions {
        trusted_proxies: config.trusted_proxies.clone(),
        cookie_secure: config.cookie_secure,
    };
    let sessions = Arc::new(AuthSessions(Arc::clone(&auth)));
    let catalog = start_catalog(
        &supervisor,
        &store,
        Some(Arc::clone(&auto_bridge) as Arc<dyn CatalogSyncListener>),
    )?;
    let subtitles = Arc::new(SubtitleServices::from_sqlite(
        Arc::clone(&embedded.repo),
        Arc::new(RealFileOps),
        Arc::new(SystemClock),
    ));
    let searches = build_search_service(&catalog, &services);
    let (library, discovery) =
        build_library_and_discovery(built_in_managers.clone(), Arc::clone(&acq_repo), &services);
    let dubbing =
        build_dubbing_service(&supervisor, &store, &services, &embedded.repo, &discovery)?;
    let scheduler = start_embedded_scheduler(
        &supervisor,
        EmbeddedSchedulerDeps {
            repo: Arc::clone(&embedded.repo),
            acq_repo: Arc::clone(&acq_repo),
            acquisitions: Arc::clone(&acquisitions),
            catalog_index: Arc::clone(&catalog.index),
            services: Arc::clone(&services),
            subtitles: Arc::clone(&subtitles),
            dubbing: Some(Arc::clone(&dubbing)),
            managers: built_in_managers.clone(),
            store: store.clone(),
            secret_key: key.clone(),
        },
    );
    auto_bridge.bind(&scheduler);
    let sources_service = Arc::new(flasharr_core::app::sources::SourceLookupService::new(
        Arc::clone(&services.registry),
        Arc::new(super::sources_wiring::EmbeddedLocalSourceProvider::new(
            Arc::clone(&embedded.repo),
        )),
        Arc::new(super::sources_wiring::EnvEgressInfo),
        Arc::new(RandomIds),
    ));
    let state = AppState::new(sessions, capabilities())
        .with_config(services)
        .with_auth(auth, client_options)
        .with_proxy_auth(config.proxy_auth.clone())
        .with_store(store)
        .with_embedded_library(Arc::clone(&embedded.repo))
        .with_engine(engine)
        .with_secret_key(key)
        .with_appdata_dir(config.data_dir.clone())
        .with_subtitles(subtitles)
        .with_dubbing(dubbing)
        .with_acquisitions(acquisitions)
        .with_placement(placement)
        .with_catalog(catalog)
        .with_searches(searches)
        .with_sources(sources_service)
        .with_library(library)
        .with_library_managers(built_in_managers)
        .with_library_admins(embedded.admins())
        .with_discovery(discovery)
        .with_tasks(supervisor.clone())
        .with_ws(WsSettings {
            allowed_origins: config.cors_origins.clone(),
            ..WsSettings::default()
        });
    let router_options = RouterOptions {
        static_dir: config.static_dir.clone(),
        cors_origins: config.cors_origins.clone(),
    };
    Ok(App {
        router: http::router(state, &router_options),
        supervisor,
    })
}

fn build_library_and_discovery(
    libraries: Vec<Arc<dyn LibraryManager>>,
    acquisitions: Arc<dyn AcquisitionRepo>,
    services: &Arc<ConfigServices>,
) -> (
    Arc<flasharr_core::app::library::LibraryService>,
    Arc<flasharr_core::app::discovery::DiscoveryService>,
) {
    let library = Arc::new(
        flasharr_core::app::library::LibraryService::new(
            flasharr_core::app::library::LibraryParts {
                libraries: libraries.clone(),
                acquisitions: Arc::clone(&acquisitions),
                clock: Arc::new(SystemClock),
            },
        )
        .with_registry(Arc::clone(&services.registry)),
    );
    let discovery = Arc::new(
        flasharr_core::app::discovery::DiscoveryService::new(
            flasharr_core::app::discovery::DiscoveryParts {
                metadata: Vec::new(),
                libraries,
                acquisitions,
            },
        )
        .with_registry(Arc::clone(&services.registry)),
    );
    (library, discovery)
}

fn build_search_service(
    catalog: &Arc<CatalogServices>,
    services: &Arc<ConfigServices>,
) -> Arc<flasharr_core::app::search::SearchService> {
    let mut fixed_sources = Vec::new();
    if let Ok(source_id) = flasharr_core::domain::ids::SourceId::new("fshare-catalog") {
        fixed_sources.push(
            Arc::new(flasharr_providers::fshare::search::FshareSearch::new(
                source_id,
                catalog.index.clone(),
            )) as Arc<dyn flasharr_core::ports::SearchSource>,
        );
    }
    Arc::new(
        flasharr_core::app::search::SearchService::new(
            fixed_sources,
            Vec::new(),
            Arc::clone(&services.bus),
            Arc::new(RandomIds),
        )
        .with_enrich_bound(Duration::from_secs(4))
        .with_registry(Arc::clone(&services.registry)),
    )
}

/// Settings, plugins and their health over a new store in `data_dir`. For tests.
pub async fn config_services(
    data_dir: &Path,
    key: SecretKey,
    demo_plugin: bool,
) -> Result<ConfigServices, CoreError> {
    config_services_on(Store::open(data_dir).await?, key, demo_plugin).await
}

/// Settings, plugins and their health over an open store.
pub async fn config_services_on(
    store: Store,
    key: SecretKey,
    demo_plugin: bool,
) -> Result<ConfigServices, CoreError> {
    let embedded_repo =
        Arc::new(SqliteEmbeddedLibraryRepo::new(store.clone())) as Arc<dyn EmbeddedCatalogStore>;
    let series = Arc::new(EmbeddedLibraryManager::new(
        LibraryKind::Sonarr,
        embedded_repo,
        Arc::new(RealFileOps),
    ));
    config_services_with_episode_library(
        store,
        key,
        demo_plugin,
        None,
        Some(series as Arc<dyn EpisodeLibrary>),
    )
    .await
}

async fn config_services_with_episode_library(
    store: Store,
    key: SecretKey,
    demo_plugin: bool,
    bus: Option<Arc<EventBus>>,
    episode_library: Option<Arc<dyn EpisodeLibrary>>,
) -> Result<ConfigServices, CoreError> {
    let bus =
        bus.unwrap_or_else(|| Arc::new(EventBus::new(EVENT_RING_CAPACITY, EVENT_CHANNEL_CAPACITY)));
    let clock: Arc<dyn Clock> = Arc::new(SystemClock);
    let repo: Arc<dyn PluginInstanceRepo> = Arc::new(SqlitePluginInstanceRepo::new(store.clone()));
    let secrets: Arc<dyn SecretStore> = Arc::new(SqliteSecretStore::new(store.clone(), key));
    let settings = SettingsService::new(
        Arc::new(SqliteSettingsRepo::new(store.clone())),
        Arc::clone(&bus),
    )
    .with_section::<DownloadSettings>()
    .with_section::<LibrarySettings>()
    .with_section::<OutsideListsSettings>()
    .with_section::<DubbingSettings>();
    let metadata_cache: Arc<dyn flasharr_core::ports::MetadataCache> =
        Arc::new(SqliteMetadataCache::new(store));
    let registry = Arc::new(Registry::new(
        plugin_descriptors(
            demo_plugin,
            metadata_cache,
            episode_library,
            Arc::clone(&secrets),
        ),
        Arc::clone(&repo),
        Arc::clone(&secrets),
    ));
    let built = registry.load_all().await?;
    tracing::info!(instances = built, "plugin instances loaded");
    let health = Arc::new(HealthMonitor::new(
        Arc::clone(&registry),
        Arc::clone(&bus),
        Arc::clone(&clock),
    ));
    let plugins = PluginService::new(PluginServiceParts {
        registry: Arc::clone(&registry),
        repo,
        secrets: Arc::clone(&secrets),
        bus: Arc::clone(&bus),
        clock,
        ids: Arc::new(RandomIds),
        health: Arc::clone(&health),
    });
    Ok(ConfigServices {
        settings: Arc::new(settings),
        plugins: Arc::new(plugins),
        health,
        secrets,
        bus,
        registry,
    })
}

/// The download engine (task M2-3). Links are refreshed through the registry's
/// resolvers (falling back to the built-in zero-config direct HTTP resolver);
/// its settings follow the `downloads` section; its progress ticker and
/// settings follower run under the supervisor.
async fn start_engine(
    supervisor: &TaskSupervisor,
    services: &ConfigServices,
    embedded_repo: Arc<SqliteEmbeddedLibraryRepo>,
    fallback_resolvers: Vec<Arc<dyn LinkResolver>>,
    bt_listen_port: Option<u16>,
) -> Result<Arc<Engine>, CoreError> {
    let registry = Arc::clone(&services.registry);
    let lookup: ResolverLookup = Arc::new(move |id: &ProviderId| {
        registry
            .link_resolvers()
            .into_iter()
            .find(|resolver| &resolver.id() == id)
            .or_else(|| {
                fallback_resolvers
                    .iter()
                    .find(|resolver| &resolver.id() == id)
                    .cloned()
            })
    });
    let engine = Engine::new(ClientId::new("engine")?, EngineConfig::default(), lookup)?;
    let bt_root = std::path::PathBuf::from(
        services
            .settings
            .get::<flasharr_engine::DownloadSettings>()
            .await
            .map(|value| value.download_root)
            .unwrap_or_else(|_| "/appData/downloads".to_owned()),
    );
    let engine_for_bt = Arc::clone(&engine);
    supervisor.spawn("engine-bittorrent", move |token| async move {
        match flasharr_engine::bt::Bt::start_with_listen_port(bt_root, bt_listen_port, token.clone())
            .await
        {
            Ok(bt) => {
                tracing::info!(
                    listen_addr = ?bt.listen_addr(),
                    configured_port = ?bt_listen_port,
                    "BitTorrent engine ready"
                );
                *(engine_for_bt
                    .set_bt()
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)) = Some(Arc::new(bt));
                token.cancelled().await;
            }
            Err(error) => {
                tracing::error!(reason = ?error, "the BitTorrent engine cannot start; torrent downloads are unavailable");
            }
        }
        Ok(())
    });
    let ticker = Arc::clone(&engine);
    supervisor.spawn("engine-progress", move |token| async move {
        ticker.run_ticker(token).await;
        Ok(())
    });
    let (follower, settings, bus) = (
        Arc::clone(&engine),
        Arc::clone(&services.settings),
        Arc::clone(&services.bus),
    );
    supervisor.spawn("engine-settings", move |token| async move {
        let engine_fut = follow_settings(
            follower,
            Arc::clone(&settings),
            Arc::clone(&bus),
            token.clone(),
        );
        let roots_fut = follow_library_roots(embedded_repo, settings, bus, token);
        tokio::join!(engine_fut, roots_fut);
        Ok(())
    });

    Ok(engine)
}

/// The acquisition pipeline (task M2-5): wired with the built-in direct HTTP
/// fallback resolver and always-active [`ImportService`] backed by the two
/// embedded `Radarr` + `Sonarr` library managers.
#[allow(clippy::too_many_arguments)]
fn start_acquisitions(
    tasks: &TaskSupervisor,
    repo: Arc<dyn AcquisitionRepo>,
    services: &ConfigServices,
    engine: Arc<Engine>,
    mut libraries: Vec<Arc<dyn LibraryManager>>,
    catalog_store: Arc<dyn EmbeddedCatalogStore>,
    fallback_resolvers: Vec<Arc<dyn LinkResolver>>,
) -> (Arc<AcquisitionService>, Arc<Placement>) {
    let providers = RegistryProviders::new(
        Arc::clone(&services.registry),
        vec![engine as Arc<dyn DownloadClient>],
    )
    .with_fallback_resolvers(fallback_resolvers);
    for reg_lib in services.registry.library_managers() {
        if !libraries
            .iter()
            .any(|existing| existing.kind() == reg_lib.kind())
        {
            libraries.push(reg_lib);
        }
    }
    let import = Some(Arc::new(
        flasharr_core::app::import::service::ImportService::new(
            flasharr_core::app::import::service::ImportParts {
                repo: Arc::clone(&repo),
                libraries,
                clock: Arc::new(SystemClock),
                bus: Arc::clone(&services.bus),
            },
        ),
    ));
    let placement = Arc::new(Placement::new(
        Arc::new(RealFileOps),
        Arc::new(
            SettingsPlacementConfig::new(Arc::clone(&services.settings))
                .with_catalog(catalog_store),
        ),
    ));
    let parts = PipelineParts {
        repo,
        providers: Arc::new(providers),
        placement: Arc::clone(&placement)
            as Arc<dyn flasharr_core::app::acquisition::PlacementStep>,
        bus: Arc::clone(&services.bus),
        clock: Arc::new(SystemClock),
        import,
    };
    let pipeline = Supervisor::new(parts, PipelineConfig::default());
    let runner = Arc::clone(&pipeline);
    tasks.spawn("acquisitions", move |token| async move {
        runner.run(token.cancelled_owned()).await;
        Ok(())
    });
    let locator_resolver = Arc::new(RegistryTorrentLocatorResolver {
        registry: Arc::clone(&services.registry),
    });
    let service = Arc::new(
        AcquisitionService::new(pipeline, Arc::new(RandomIds))
            .with_locator_resolver(locator_resolver),
    );
    (service, placement)
}

/// Resolves opaque `prowlarr-ref://<id>` locators through any live
/// [`ProwlarrResolver`] in the plugin registry before dedupe, planning,
/// persistence, or handing a torrent URL to the BitTorrent engine.
struct RegistryTorrentLocatorResolver {
    registry: Arc<Registry>,
}

#[async_trait]
impl TorrentLocatorResolver for RegistryTorrentLocatorResolver {
    async fn resolve_locator(&self, locator: Locator) -> Result<Locator, CoreError> {
        let (info_hash, reference) = match &locator {
            Locator::Torrent {
                info_hash,
                source: TorrentSource::TorrentUrl { url },
            } => {
                let Some(reference) = url.expose().strip_prefix("prowlarr-ref://") else {
                    return Ok(locator);
                };
                let reference = reference.trim();
                if reference.is_empty() {
                    return Err(CoreError::invalid(
                        "Prowlarr download reference is empty; please search again.",
                    ));
                }
                (info_hash.clone(), reference.to_owned())
            }
            _ => return Ok(locator),
        };

        let resolvers: Vec<Arc<ProwlarrResolver>> = self
            .registry
            .instances()
            .into_iter()
            .filter_map(|live| {
                live.instance
                    .extensions
                    .get(PROWLARR_RESOLVER_KEY)
                    .and_then(|ext| Arc::clone(ext).downcast::<ProwlarrResolver>().ok())
            })
            .collect();

        for resolver in resolvers {
            if let Some(resolved) = resolver.resolve_ref(&reference).await? {
                return match resolved {
                    ResolvedProwlarrRef::Magnet {
                        info_hash: resolved_hash,
                        uri,
                    } => Ok(Locator::Torrent {
                        info_hash: Some(resolved_hash),
                        source: TorrentSource::Magnet {
                            uri: SensitiveUrl::new(uri),
                        },
                    }),
                    ResolvedProwlarrRef::Torrent(torrent) => {
                        let (resolved_locator, _) =
                            locator_from_torrent_bytes(&torrent.bytes, None)?;
                        Ok(resolved_locator)
                    }
                };
            }
        }

        if let Some(hash) = info_hash {
            return Ok(Locator::Torrent {
                info_hash: Some(hash.clone()),
                source: TorrentSource::Magnet {
                    uri: SensitiveUrl::new(format!("magnet:?xt=urn:btih:{hash}")),
                },
            });
        }

        Err(CoreError::invalid(
            "Prowlarr download reference expired; please search again.",
        ))
    }
}

fn build_auth(store: &Store, key: SecretKey) -> AuthService {
    let ports = AuthPorts {
        users: Arc::new(SqliteUserRepo::new(store.clone())),
        sessions: Arc::new(SqliteSessionRepo::new(store.clone())),
        secrets: Arc::new(SqliteSecretStore::new(store.clone(), key)),
        clock: Arc::new(SystemClock),
    };
    AuthService::new(ports, SessionPolicy::default())
}

/// Every plugin type of this build. External `sonarr` / `radarr` plugins are
/// superseded by the built-in [`EmbeddedLibraryManager`] instances; all M3
/// indexers, public trackers, subtitle providers, media servers, and generic
/// HTTP/debrid resolvers are registered here.
fn plugin_descriptors(
    demo_plugin: bool,
    cache: Arc<dyn flasharr_core::ports::MetadataCache>,
    episode_library: Option<Arc<dyn EpisodeLibrary>>,
    secrets: Arc<dyn SecretStore>,
) -> Vec<PluginDescriptor> {
    let stremio = match episode_library {
        Some(library) => flasharr_providers::stremio::descriptor_with_library(library),
        None => flasharr_providers::stremio::descriptor(),
    };
    let mut descriptors = vec![
        flasharr_providers::fshare::descriptor_with_secrets(secrets),
        flasharr_providers::prowlarr::descriptor(),
        flasharr_providers::qbittorrent::descriptor(),
        stremio,
        flasharr_providers::tmdb::descriptor(Arc::clone(&cache)),
        flasharr_providers::torbox::descriptor(),
        flasharr_providers::tvdb::descriptor(cache),
        flasharr_providers::torznab::descriptor(),
        flasharr_providers::http_host::descriptor(),
    ];
    descriptors.extend(flasharr_providers::stream_plugins::descriptors());
    descriptors.extend(flasharr_providers::trackers_anime::descriptors());
    descriptors.extend(flasharr_providers::trackers_general::descriptors());
    descriptors.extend(flasharr_providers::subtitles::descriptors());
    descriptors.extend(flasharr_providers::mediaserver::descriptors());
    descriptors.extend(flasharr_providers::alerts::descriptors());
    if demo_plugin {
        descriptors.push(demo_plugin::descriptor());
    }
    descriptors
}

/// Starts the Dubarr V2 BFF service, its SSE → WS relay, and webhook outbox dispatcher.
fn build_dubbing_service(
    supervisor: &TaskSupervisor,
    store: &Store,
    services: &Arc<ConfigServices>,
    embedded_repo: &Arc<SqliteEmbeddedLibraryRepo>,
    discovery: &Arc<flasharr_core::app::discovery::DiscoveryService>,
) -> Result<Arc<flasharr_core::app::dubbing::DubbingService>, CoreError> {
    let client = Arc::new(flasharr_providers::dubbing::HttpDubbingClient::new()?)
        as Arc<dyn flasharr_core::app::dubbing::DubbingClient>;
    let outbox = Arc::new(flasharr_store::SqliteDubbingWebhookOutboxRepo::new(
        store.clone(),
    )) as Arc<dyn flasharr_core::app::dubbing::DubbingWebhookOutboxStore>;
    let service = Arc::new(
        flasharr_core::app::dubbing::DubbingService::new(
            Arc::clone(&services.settings),
            Arc::clone(&services.secrets),
            Arc::clone(embedded_repo) as Arc<dyn EmbeddedCatalogStore>,
            client,
            Some(Arc::clone(discovery)),
        )
        .with_outbox(outbox),
    );
    let (relay_settings, relay_secrets, relay_bus) = (
        Arc::clone(&services.settings),
        Arc::clone(&services.secrets),
        Arc::clone(&services.bus),
    );
    supervisor.spawn("dubbing-sse-relay", move |token| async move {
        super::dubbing_relay::run_dubbing_relay(relay_settings, relay_secrets, relay_bus, token)
            .await;
        Ok(())
    });
    let outbox_service = Arc::clone(&service);
    supervisor.spawn("dubbing-webhook-outbox", move |token| async move {
        let mut interval = tokio::time::interval(std::time::Duration::from_secs(10));
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            tokio::select! {
                () = token.cancelled() => break,
                _ = interval.tick() => {
                    if let Err(error) = outbox_service.dispatch_due_webhooks(20).await {
                        tracing::warn!(%error, "dubbing webhook outbox dispatch failed");
                    }
                }
            }
        }
        Ok(())
    });
    Ok(service)
}

/// Runs the health checks on their own schedule (`ACCEPTANCE.md` B-RT-10).
fn start_health_checks(supervisor: &TaskSupervisor, health: Arc<HealthMonitor>) {
    supervisor.spawn("provider-health", move |token| async move {
        health.run(HEALTH_INTERVAL, token.cancelled_owned()).await;
        Ok(())
    });
}

/// The catalog index and folder sources (task M3-4 part B), with the background
/// sync task: at startup the stale "syncing" status is reset (rule 47, FIX) and
/// the catalog re-syncs when empty or older than 24 h; afterwards it syncs
/// daily at 01:00 (`specs/fshare.md` rule 36).
fn start_catalog(
    supervisor: &TaskSupervisor,
    store: &Store,
    on_synced: Option<Arc<dyn CatalogSyncListener>>,
) -> Result<Arc<CatalogServices>, CoreError> {
    let index = Arc::new(SqliteCatalogIndex::new(store.clone()));
    let source_repo = Arc::new(SqliteCatalogSourceRepo::new(store.clone()));
    let sync = Arc::new(SyncService::new(
        Arc::clone(&source_repo),
        Arc::clone(&index),
    )?);
    let services = Arc::new(CatalogServices {
        index,
        source_repo: Arc::clone(&source_repo),
        sync: Arc::clone(&sync),
        on_synced: on_synced.clone(),
    });
    // The task reads the configured sources before each sync, so a source
    // added through the API is picked up without a restart.
    let runner = Arc::clone(&sync);
    let reader = Arc::clone(&source_repo);
    supervisor.spawn("catalog-sync", move |token| async move {
        // Rule 47 FIX: a crash mid-sync leaves "syncing" behind; reset it.
        runner.reset_stale_status().await;
        if runner.is_stale().await {
            tracing::info!("the catalog is stale; running the initial sync");
            run_one_sync(&runner, &reader, false, on_synced.as_deref()).await;
        }
        loop {
            // Daily at ~01:00 UTC (`specs/fshare.md` rule 36).
            let next = daily_wait();
            tokio::select! {
                _ = tokio::time::sleep(next) => {
                    run_one_sync(&runner, &reader, true, on_synced.as_deref()).await;
                }
                () = token.cancelled() => {
                    tracing::debug!("the catalog sync task is stopping");
                    return Ok(());
                }
            }
        }
    });
    Ok(services)
}

/// Reads the configured sources and runs one sync. A source failure is
/// recorded by the sync service, which keeps that source's previous items
/// (rules 41 and 48).
async fn run_one_sync(
    sync: &Arc<SyncService<SqliteCatalogSourceRepo, SqliteCatalogIndex>>,
    repo: &Arc<SqliteCatalogSourceRepo>,
    incremental: bool,
    on_synced: Option<&dyn CatalogSyncListener>,
) {
    let records = match catalog::source_records(repo).await {
        Ok(records) => records,
        Err(error) => {
            tracing::error!(%error, "cannot read the catalog sources");
            return;
        }
    };
    if records.is_empty() {
        tracing::info!("no folder sources configured; the catalog sync is skipped");
        return;
    }
    match sync.sync_with_mode(records, incremental).await {
        Ok(_) => {
            if let Some(hook) = on_synced {
                hook.on_catalog_synced().await;
            }
        }
        Err(error) => tracing::error!(%error, "the catalog sync failed"),
    }
}

/// Time until the next scheduled catalog sync: 02:00 Vietnam time (UTC+7),
/// i.e. 19:00 UTC the previous day. Keeps the legacy nightly window.
fn daily_wait() -> std::time::Duration {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs());
    let secs = secs.unwrap_or(0) % 86_400;
    // 19:00 UTC = 02:00 ICT (UTC+7) the next calendar day.
    let target: u64 = 19 * 3_600;
    let remaining = if secs < target {
        target - secs
    } else {
        86_400 - secs + target
    };
    std::time::Duration::from_secs(remaining.max(60))
}

fn demo_enabled() -> bool {
    std::env::var(demo_plugin::DEMO_PLUGIN_VAR).is_ok_and(|value| value.trim() == "1")
}

/// Features this build offers. Each slice adds its name when it is wired.
fn capabilities() -> Vec<String> {
    vec![
        "auth".to_owned(),
        "settings".to_owned(),
        "plugins".to_owned(),
        "acquisitions".to_owned(),
        "catalog".to_owned(),
        "search".to_owned(),
        "library".to_owned(),
        "discovery".to_owned(),
    ]
}

#[cfg(test)]
#[path = "wiring_tests.rs"]
mod tests;
