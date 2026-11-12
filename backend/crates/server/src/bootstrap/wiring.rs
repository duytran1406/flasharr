//! The composition root: builds every service and adapter and hands them to the
//! HTTP layer. Later tasks construct their services here; a new plugin adds one
//! registration line in [`plugin_descriptors`].

use std::{path::Path, sync::Arc, time::Duration};

use axum::Router;
use flasharr_core::{
    app::{
        auth::{AuthPorts, AuthService, SessionPolicy},
        events::EventBus,
        plugins::{HealthMonitor, PluginDescriptor, PluginService, PluginServiceParts},
        registry::Registry,
        settings::SettingsService,
    },
    domain::CoreError,
    ports::{Clock, PluginInstanceRepo, SecretStore},
};
use flasharr_store::{
    SecretKey, SqlitePluginInstanceRepo, SqliteSecretStore, SqliteSessionRepo, SqliteSettingsRepo,
    SqliteUserRepo, Store,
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
        state::{AppState, ConfigServices, EVENT_CHANNEL_CAPACITY, EVENT_RING_CAPACITY},
        ws::WsSettings,
        RouterOptions,
    },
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
    start_health_checks(&supervisor, Arc::clone(&services.health));
    let auth = Arc::new(build_auth(&store, key));
    let client_options = ClientOptions {
        trusted_proxies: config.trusted_proxies.clone(),
        cookie_secure: config.cookie_secure,
    };
    let sessions = Arc::new(AuthSessions(Arc::clone(&auth)));
    let state = AppState::new(sessions, capabilities())
        .with_config(services)
        .with_auth(auth, client_options)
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
    let settings = SettingsService::new(Arc::new(SqliteSettingsRepo::new(store)), Arc::clone(&bus));
    let registry = Arc::new(Registry::new(
        plugin_descriptors(demo_plugin),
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
        registry,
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
    })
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
fn plugin_descriptors(demo_plugin: bool) -> Vec<PluginDescriptor> {
    let mut descriptors = vec![flasharr_providers::fshare::descriptor()];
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

fn demo_enabled() -> bool {
    std::env::var(demo_plugin::DEMO_PLUGIN_VAR).is_ok_and(|value| value.trim() == "1")
}

/// Features this build offers. Each slice adds its name when it is wired.
fn capabilities() -> Vec<String> {
    vec![
        "auth".to_owned(),
        "settings".to_owned(),
        "plugins".to_owned(),
    ]
}

#[cfg(test)]
#[path = "wiring_tests.rs"]
mod tests;
