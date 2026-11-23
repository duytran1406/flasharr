//! The composition root: builds every service and adapter and hands them to the
//! HTTP layer. Later tasks construct their services here; a new plugin adds one
//! registration line in [`plugin_descriptors`].

use std::{path::Path, sync::Arc, time::Duration};

use axum::Router;
use flasharr_core::{
    app::{
        acquisition::{
            AcquisitionService, PipelineConfig, PipelineParts, RegistryProviders, Supervisor,
        },
        auth::{AuthPorts, AuthService, SessionPolicy},
        events::EventBus,
        import::Placement,
        plugins::{HealthMonitor, PluginDescriptor, PluginService, PluginServiceParts},
        registry::Registry,
        settings::{LibrarySettings, SettingsService},
    },
    domain::{
        ids::{ClientId, ProviderId},
        CoreError,
    },
    ports::{AcquisitionRepo, Clock, DownloadClient, PluginInstanceRepo, SecretStore},
};
use flasharr_engine::{follow_settings, DownloadSettings, Engine, EngineConfig, ResolverLookup};
use flasharr_providers::fshare::folders::sync::SyncService;
use flasharr_store::{
    SecretKey, SqliteAcquisitionRepo, SqliteCatalogIndex, SqliteCatalogSourceRepo,
    SqliteMetadataCache, SqlitePluginInstanceRepo, SqliteSecretStore, SqliteSessionRepo,
    SqliteSettingsRepo, SqliteUserRepo, Store,
};

use super::{
    demo_plugin,
    system::{RandomIds, SystemClock},
    tasks::TaskSupervisor,
};
use crate::{
    config::ServerConfig,
    http::{
        self,
        auth_adapters::AuthSessions,
        client::ClientOptions,
        routes::catalog::{self, CatalogServices},
        state::{AppState, ConfigServices, EVENT_CHANNEL_CAPACITY, EVENT_RING_CAPACITY},
        ws::WsSettings,
        RouterOptions,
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

/// Builds the application from its configuration: opens the database in the
/// data directory once, loads the secret key, builds the services and starts the
/// background tasks.
pub async fn build(config: &ServerConfig) -> Result<App, CoreError> {
    let supervisor = TaskSupervisor::new();
    let store = Store::open(&config.data_dir).await?;
    let key = SecretKey::load(&config.data_dir)?;
    let services = Arc::new(config_services_on(store.clone(), key.clone(), demo_enabled()).await?);
    super::qbit_tasks::start(
        &supervisor,
        Arc::clone(&services.registry),
        Arc::clone(&services.bus),
    );
    start_health_checks(&supervisor, Arc::clone(&services.health));
    start_qbit_migration(&supervisor, &store, &services);
    let engine = start_engine(&supervisor, &services).await?;
    let acquisitions = start_acquisitions(&supervisor, &store, &services, engine);
    let auth = Arc::new(build_auth(&store, key));
    let client_options = ClientOptions {
        trusted_proxies: config.trusted_proxies.clone(),
        cookie_secure: config.cookie_secure,
    };
    let sessions = Arc::new(AuthSessions(Arc::clone(&auth)));
    let catalog = start_catalog(&supervisor, &store)?;
    let searches = Arc::new(
        flasharr_core::app::search::SearchService::new(
            vec![Arc::new(
                flasharr_providers::fshare::search::FshareSearch::new(
                    flasharr_core::domain::ids::SourceId::new("fshare-catalog")?,
                    catalog.index.clone(),
                ),
            )],
            Vec::new(),
            Arc::clone(&services.bus),
            Arc::new(RandomIds),
        )
        .with_registry(Arc::clone(&services.registry)),
    );
    // M5-5: the library API reads through the same managers import uses.
    let library = {
        let managers = services.registry.library_managers();
        (!managers.is_empty()).then(|| {
            Arc::new(flasharr_core::app::library::LibraryService::new(
                flasharr_core::app::library::LibraryParts {
                    libraries: managers,
                    acquisitions: Arc::new(SqliteAcquisitionRepo::new(store.clone())),
                    clock: Arc::new(SystemClock),
                },
            ))
        })
    };
    // M7-1: the discovery API browses metadata with library state merged in.
    let discovery = {
        let metadata = services.registry.metadata_providers();
        let libraries = services.registry.library_managers();
        (!metadata.is_empty()).then(|| {
            Arc::new(flasharr_core::app::discovery::DiscoveryService::new(
                flasharr_core::app::discovery::DiscoveryParts {
                    metadata,
                    libraries,
                    acquisitions: Arc::new(SqliteAcquisitionRepo::new(store.clone())),
                },
            ))
        })
    };
    let state = AppState::new(sessions, capabilities())
        .with_config(services)
        .with_auth(auth, client_options)
        .with_acquisitions(acquisitions)
        .with_catalog(catalog)
        .with_searches(searches)
        .with_library_if(library)
        .with_discovery_if(discovery)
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
    let bus = Arc::new(EventBus::new(EVENT_RING_CAPACITY, EVENT_CHANNEL_CAPACITY));
    let clock: Arc<dyn Clock> = Arc::new(SystemClock);
    let repo: Arc<dyn PluginInstanceRepo> = Arc::new(SqlitePluginInstanceRepo::new(store.clone()));
    let secrets: Arc<dyn SecretStore> = Arc::new(SqliteSecretStore::new(store.clone(), key));
    let settings = SettingsService::new(
        Arc::new(SqliteSettingsRepo::new(store.clone())),
        Arc::clone(&bus),
    )
    .with_section::<DownloadSettings>()
    .with_section::<LibrarySettings>();
    let metadata_cache: Arc<dyn flasharr_core::ports::MetadataCache> =
        Arc::new(SqliteMetadataCache::new(store.clone()));
    let registry = Arc::new(Registry::new(
        plugin_descriptors(demo_plugin, metadata_cache),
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
        secrets,
        bus: Arc::clone(&bus),
        clock,
        ids: Arc::new(RandomIds),
        health: Arc::clone(&health),
    });
    Ok(ConfigServices {
        settings: Arc::new(settings),
        plugins: Arc::new(plugins),
        health,
        bus,
        registry,
    })
}

/// One-shot qBittorrent record import (M11 T-C). Off by default; the flag is
/// checked before a task is spawned, so a normal boot is unchanged. Records
/// only: no torrent data is moved or deleted (ADR-0018).
fn start_qbit_migration(supervisor: &TaskSupervisor, store: &Store, services: &ConfigServices) {
    if !flasharr_providers::qbittorrent::migration::requested() {
        return;
    }
    let registry = Arc::clone(&services.registry);
    let repo: Arc<dyn AcquisitionRepo> = Arc::new(SqliteAcquisitionRepo::new(store.clone()));
    let clock: Arc<dyn Clock> = Arc::new(SystemClock);
    supervisor.spawn("qbit-migration", move |token| async move {
        tokio::select! {
            result = flasharr_providers::qbittorrent::migration::run(&registry, repo, clock) => {
                if let Err(error) = result {
                    tracing::error!(%error, "the qBittorrent record migration failed");
                }
            }
            () = token.cancelled() => {
                tracing::debug!("the qBittorrent record migration is stopping");
            }
        }
        Ok(())
    });
}

/// The download engine (task M2-3). Links are refreshed through the registry's
/// resolvers; its settings follow the `downloads` section; its progress ticker
/// and settings follower run under the supervisor. Routes arrive with M2-7.
///
/// qBittorrent pollers are deliberately **not** started here:
/// [`super::qbit_tasks::start`] already owns them and reconciles them when the
/// instances section changes. Starting them in both places gave every instance
/// two pollers, and only the reconciled one was ever cancelled — so a stale
/// poller outlived a credential change and kept retrying with the old secret.
async fn start_engine(
    supervisor: &TaskSupervisor,
    services: &ConfigServices,
) -> Result<Arc<Engine>, CoreError> {
    let registry = Arc::clone(&services.registry);
    let lookup: ResolverLookup = Arc::new(move |id: &ProviderId| {
        registry
            .link_resolvers()
            .into_iter()
            .find(|resolver| &resolver.id() == id)
    });
    let engine = Engine::new(ClientId::new("engine")?, EngineConfig::default(), lookup)?;
    // The embedded BitTorrent engine (ADR-0018): one session per process,
    // started under the task supervisor, stopped with it. Its handle hangs
    // off the engine's run context for torrent jobs.
    let bt_root = std::path::PathBuf::from(
        services
            .settings
            .get::<flasharr_engine::DownloadSettings>()
            .await
            .map(|value| value.download_root)
            .unwrap_or_else(|_| "/appData/downloads".to_owned()),
    );
    let engine_for_bt = Arc::clone(&engine);
    let bt_root_for_task = bt_root.clone();
    supervisor.spawn("engine-bittorrent", move |token| async move {
        // The session's cancellation token IS the supervisor's token, so a
        // shutdown kills the session and this task together.
        match flasharr_engine::bt::Bt::start(bt_root_for_task, token.clone()).await {
            Ok(bt) => {
                *(engine_for_bt.set_bt()
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)) = Some(Arc::new(bt));
                // Park until shutdown cancels the token; the session stops
                // with it.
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
        follow_settings(follower, settings, bus, token).await;
        Ok(())
    });

    Ok(engine)
}

/// The acquisition pipeline (task M2-5): the service the HTTP layer will call
/// (routes arrive with M2-7) and the supervisor loop that drives acquisitions,
/// started under the task supervisor and stopped with it. The engine is held by
/// the pipeline's provider lookup. Placement moves or links finished files into
/// the library roots from the `library` settings; with no roots set they stay
/// in the download folder.
fn start_acquisitions(
    tasks: &TaskSupervisor,
    store: &Store,
    services: &ConfigServices,
    engine: Arc<Engine>,
) -> Arc<AcquisitionService> {
    let repo: Arc<dyn AcquisitionRepo> = Arc::new(SqliteAcquisitionRepo::new(store.clone()));
    let providers = RegistryProviders::new(
        Arc::clone(&services.registry),
        vec![engine as Arc<dyn DownloadClient>],
    );
    // Every configured manager, so a movie goes to Radarr and a series to
    // Sonarr even when both are set up.
    let libraries = services.registry.library_managers();
    let import = if libraries.is_empty() {
        None
    } else {
        Some(Arc::new(
            flasharr_core::app::import::service::ImportService::new(
                flasharr_core::app::import::service::ImportParts {
                    repo: Arc::clone(&repo),
                    libraries,
                    clock: Arc::new(SystemClock),
                    bus: Arc::clone(&services.bus),
                },
            ),
        ))
    };
    let parts = PipelineParts {
        repo,
        providers: Arc::new(providers),
        placement: Arc::new(Placement::new(
            Arc::new(RealFileOps),
            Arc::new(SettingsPlacementConfig::new(Arc::clone(&services.settings))),
        )),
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
    Arc::new(AcquisitionService::new(pipeline, Arc::new(RandomIds)))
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

/// Every plugin type of this build. Each adapter adds one line here.
fn plugin_descriptors(
    demo_plugin: bool,
    cache: Arc<dyn flasharr_core::ports::MetadataCache>,
) -> Vec<PluginDescriptor> {
    let mut descriptors = vec![
        flasharr_providers::fshare::descriptor(),
        flasharr_providers::arr::descriptor::sonarr(),
        flasharr_providers::arr::descriptor::radarr(),
        flasharr_providers::prowlarr::descriptor(),
        flasharr_providers::stremio::descriptor(),
        flasharr_providers::tmdb::descriptor(Arc::clone(&cache)),
        flasharr_providers::torbox::descriptor(),
        flasharr_providers::qbittorrent::descriptor(),
        flasharr_providers::tvdb::descriptor(cache),
    ];
    if demo_plugin {
        descriptors.push(demo_plugin::descriptor());
    }
    descriptors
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
            run_one_sync(&runner, &reader, false).await;
        }
        loop {
            // Daily at ~01:00 UTC (`specs/fshare.md` rule 36).
            let next = daily_wait();
            tokio::select! {
                _ = tokio::time::sleep(next) => {
                    run_one_sync(&runner, &reader, true).await;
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
    if let Err(error) = sync.sync_with_mode(records, incremental).await {
        tracing::error!(%error, "the catalog sync failed");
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
        "torrents".to_owned(),
    ]
}

#[cfg(test)]
#[path = "wiring_tests.rs"]
mod tests;
