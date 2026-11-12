//! State shared by every handler.
//!
//! Later tasks add their services here (settings, auth, plugins) and construct
//! them in `bootstrap/wiring.rs`.

use std::sync::Arc;

use flasharr_core::app::settings::SettingsService;
use flasharr_core::app::{events::EventBus, plugins::HealthMonitor, plugins::PluginService};

use super::{auth_layer::SessionValidator, error::ApiError};

/// Settings, plugin instances and their health (tasks M1-4 and M1-12).
pub struct ConfigServices {
    pub settings: Arc<SettingsService>,
    pub plugins: Arc<PluginService>,
    pub health: Arc<HealthMonitor>,
    pub bus: Arc<EventBus>,
}

/// Cheap to clone: every field is shared.
#[derive(Clone)]
pub struct AppState {
    /// Checks session cookies.
    pub sessions: Arc<dyn SessionValidator>,
    /// Feature names this build offers, for `GET /api/capabilities`.
    pub capabilities: Arc<Vec<String>>,
    /// Settings and plugins. `None` only in tests that do not need them.
    pub config: Option<Arc<ConfigServices>>,
}

impl AppState {
    /// State with the given session validator and feature list.
    pub fn new(sessions: Arc<dyn SessionValidator>, capabilities: Vec<String>) -> Self {
        Self {
            sessions,
            capabilities: Arc::new(capabilities),
            config: None,
        }
    }

    /// The same state with settings and plugin services.
    #[must_use]
    pub fn with_config(mut self, config: Arc<ConfigServices>) -> Self {
        self.config = Some(config);
        self
    }

    /// The settings and plugin services, or `503 unavailable` when this state
    /// was built without them.
    pub fn config(&self) -> Result<&ConfigServices, ApiError> {
        self.config.as_deref().ok_or_else(|| {
            ApiError::new(
                super::error::ErrorCode::Unavailable,
                "Settings are not available in this build.",
            )
        })
    }
}
