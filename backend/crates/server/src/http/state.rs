//! State shared by every handler.
//!
//! Later tasks add their services here (settings, auth, plugins) and construct
//! them in `bootstrap/wiring.rs`.

use std::sync::Arc;

use flasharr_core::app::events::EventBus;

use super::{auth_layer::SessionValidator, ws::WsSettings};
use crate::bootstrap::tasks::TaskSupervisor;

/// Events kept per topic for clients that reconnect.
pub const EVENT_RING_CAPACITY: usize = 256;
/// Events the live channel holds before a slow WebSocket starts missing them.
pub const EVENT_CHANNEL_CAPACITY: usize = 1024;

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
}
