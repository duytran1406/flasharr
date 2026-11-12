//! The composition root: builds every service and adapter and hands them to the
//! HTTP layer. Later tasks construct their services here; a new plugin adds one
//! registration line.

use std::sync::Arc;

use axum::Router;
use flasharr_core::{
    app::auth::{AuthPorts, AuthService, SessionPolicy},
    domain::CoreError,
};
use flasharr_store::{SecretKey, SqliteSecretStore, SqliteSessionRepo, SqliteUserRepo, Store};

use crate::{
    config::ServerConfig,
    http::{
        self, auth_adapters::AuthSessions, client::ClientOptions, state::AppState, RouterOptions,
    },
};

use super::{clock::SystemClock, tasks::TaskSupervisor};

/// Everything the process runs.
pub struct App {
    pub router: Router,
    pub supervisor: TaskSupervisor,
}

/// Builds the application from its configuration: opens the database in the
/// data directory, loads the secret key, and wires the services.
pub async fn build(config: &ServerConfig) -> Result<App, CoreError> {
    let supervisor = TaskSupervisor::new();
    let store = Store::open(&config.data_dir).await?;
    let key = SecretKey::load(&config.data_dir)?;
    let auth = Arc::new(build_auth(&store, key));
    let options = ClientOptions {
        trusted_proxies: config.trusted_proxies.clone(),
        cookie_secure: config.cookie_secure,
    };
    let sessions = Arc::new(AuthSessions(Arc::clone(&auth)));
    let state = AppState::new(sessions, capabilities()).with_auth(auth, options);
    let router_options = RouterOptions {
        static_dir: config.static_dir.clone(),
        cors_origins: config.cors_origins.clone(),
    };
    Ok(App {
        router: http::router(state, &router_options),
        supervisor,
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

/// Features this build offers. Each slice adds its name when it is wired.
fn capabilities() -> Vec<String> {
    vec!["auth".to_owned()]
}
