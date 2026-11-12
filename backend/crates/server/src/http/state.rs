//! State shared by every handler.
//!
//! Later tasks add their services here (settings, auth, plugins) and construct
//! them in `bootstrap/wiring.rs`.

use std::sync::Arc;

use super::auth_layer::SessionValidator;

/// Cheap to clone: every field is shared.
#[derive(Clone)]
pub struct AppState {
    /// Checks session cookies.
    pub sessions: Arc<dyn SessionValidator>,
    /// Feature names this build offers, for `GET /api/capabilities`.
    pub capabilities: Arc<Vec<String>>,
}

impl AppState {
    /// State with the given session validator and feature list.
    pub fn new(sessions: Arc<dyn SessionValidator>, capabilities: Vec<String>) -> Self {
        Self {
            sessions,
            capabilities: Arc::new(capabilities),
        }
    }
}
