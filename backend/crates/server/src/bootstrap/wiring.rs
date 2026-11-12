//! The composition root: builds every service and adapter and hands them to the
//! HTTP layer. Later tasks construct their services here; a new plugin adds one
//! registration line.

use std::sync::Arc;

use axum::Router;

use crate::{
    config::ServerConfig,
    http::{self, auth_layer::RejectAllSessions, state::AppState, ws::WsSettings, RouterOptions},
};

use super::tasks::TaskSupervisor;

/// Everything the process runs.
pub struct App {
    pub router: Router,
    pub supervisor: TaskSupervisor,
}

/// Builds the application from its configuration.
pub fn build(config: &ServerConfig) -> App {
    let supervisor = TaskSupervisor::new();
    // Task M1-5 replaces this with the auth service.
    let sessions = Arc::new(RejectAllSessions);
    let state = AppState::new(sessions, capabilities())
        .with_tasks(supervisor.clone())
        .with_ws(WsSettings {
            allowed_origins: config.cors_origins.clone(),
            ..WsSettings::default()
        });
    let options = RouterOptions {
        static_dir: config.static_dir.clone(),
        cors_origins: config.cors_origins.clone(),
    };
    App {
        router: http::router(state, &options),
        supervisor,
    }
}

/// Features this build offers. Each slice adds its name when it is wired.
fn capabilities() -> Vec<String> {
    Vec::new()
}
