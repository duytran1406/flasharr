//! `GET /api/ws`: the realtime feed (ARCHITECTURE section 8, `adr/0003`).
//!
//! The route sits behind the session layer like every other non-public route, so
//! an upgrade without a valid session is refused with 401 before it gets here.
//! This handler then checks the `Origin` header and hands the socket to a
//! session task started through the task supervisor.

mod feed;
pub mod protocol;
mod session;
mod views;

use std::sync::Arc;
use std::time::Duration;

use axum::{
    extract::{
        ws::{rejection::WebSocketUpgradeRejection, WebSocketUpgrade},
        State,
    },
    http::{header, HeaderMap},
    response::{IntoResponse, Response},
};

use super::{
    error::{ApiError, ErrorCode},
    state::AppState,
};

/// Timings and limits of the feed. The defaults are the production values.
#[derive(Debug, Clone)]
pub struct WsSettings {
    /// Events of one topic are batched and sent once per tick.
    pub tick: Duration,
    pub ping_interval: Duration,
    /// The socket is closed when this many pings are unanswered.
    pub max_unanswered_pings: u32,
    /// Messages waiting to be written. When it is full the socket gets `resync`.
    pub queue_capacity: usize,
    /// A single write that takes longer than this ends the connection.
    pub write_timeout: Duration,
    /// Origins allowed besides the server's own host: the configured CORS origins.
    pub allowed_origins: Vec<String>,
}

impl Default for WsSettings {
    fn default() -> Self {
        Self {
            tick: Duration::from_millis(500),
            ping_interval: Duration::from_secs(15),
            max_unanswered_pings: 2,
            queue_capacity: 64,
            write_timeout: Duration::from_secs(10),
            allowed_origins: Vec::new(),
        }
    }
}

/// Largest message a client may send. Client messages are small.
const MAX_CLIENT_MESSAGE: usize = 16 * 1024;

/// Upgrades the connection and starts its session.
pub async fn upgrade(
    State(state): State<AppState>,
    headers: HeaderMap,
    upgrade: Result<WebSocketUpgrade, WebSocketUpgradeRejection>,
) -> Response {
    if !origin_allowed(&headers, &state.ws.allowed_origins) {
        return ApiError::new(
            ErrorCode::Forbidden,
            "WebSocket connections from this origin are not allowed.",
        )
        .into_response();
    }
    let upgrade = match upgrade {
        Ok(upgrade) => upgrade,
        Err(rejection) => return ApiError::bad_request(rejection.body_text()).into_response(),
    };
    let bus = state.events.clone();
    let runs = Arc::clone(&state.search_runs);
    let settings = (*state.ws).clone();
    let tasks = state.tasks.clone();
    let state = state.clone();
    upgrade
        .max_message_size(MAX_CLIENT_MESSAGE)
        .on_upgrade(move |socket| async move {
            let state_for_session = state.clone();
            tasks.spawn("websocket", move |shutdown| {
                session::run(socket, state_for_session, bus, runs, settings, shutdown)
            });
        })
}

/// A browser always sends `Origin` with a WebSocket handshake (RFC 6455 section
/// 4.1). It is accepted when it names this server's own host, or one of the
/// configured CORS origins. A request without `Origin` does not come from a
/// browser, so another site cannot have caused it; it still needs a session.
fn origin_allowed(headers: &HeaderMap, allowed: &[String]) -> bool {
    let Some(origin) = headers.get(header::ORIGIN) else {
        return true;
    };
    let Ok(origin) = origin.to_str() else {
        return false;
    };
    if allowed
        .iter()
        .any(|allowed| allowed.eq_ignore_ascii_case(origin))
    {
        return true;
    }
    let host = headers
        .get(header::HOST)
        .and_then(|host| host.to_str().ok());
    let authority = origin
        .strip_prefix("http://")
        .or_else(|| origin.strip_prefix("https://"));
    matches!((authority, host), (Some(authority), Some(host)) if authority.eq_ignore_ascii_case(host))
}

#[cfg(test)]
mod tests;
