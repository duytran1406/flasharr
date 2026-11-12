//! State shared by every handler.
//!
//! Later tasks add their services here (settings, auth, plugins) and construct
//! them in `bootstrap/wiring.rs`.

use std::sync::Arc;

use flasharr_core::app::auth::AuthService;

use super::{
    auth_layer::SessionValidator,
    client::ClientOptions,
    error::{ApiError, ErrorCode},
};

/// Cheap to clone: every field is shared.
#[derive(Clone)]
pub struct AppState {
    /// Checks session cookies.
    pub sessions: Arc<dyn SessionValidator>,
    /// Feature names this build offers, for `GET /api/capabilities`.
    pub capabilities: Arc<Vec<String>>,
    /// Users, sessions and the API key. `None` only in tests that do not need it.
    pub auth: Option<Arc<AuthService>>,
    /// Trusted proxies and cookie security.
    pub client_options: Arc<ClientOptions>,
}

impl AppState {
    /// State with the given session validator and feature list.
    pub fn new(sessions: Arc<dyn SessionValidator>, capabilities: Vec<String>) -> Self {
        Self {
            sessions,
            capabilities: Arc::new(capabilities),
            auth: None,
            client_options: Arc::new(ClientOptions::default()),
        }
    }

    /// The same state with the auth service and client options set.
    pub fn with_auth(mut self, auth: Arc<AuthService>, options: ClientOptions) -> Self {
        self.auth = Some(auth);
        self.client_options = Arc::new(options);
        self
    }

    /// The auth service, or `503 unavailable` if this build has none.
    pub fn auth(&self) -> Result<&Arc<AuthService>, ApiError> {
        self.auth
            .as_ref()
            .ok_or_else(|| ApiError::new(ErrorCode::Unavailable, "Login is not available."))
    }
}
