//! The HTTP surface of the server.

pub mod routes;

use axum::{routing::get, Router};

/// Builds the router with every route the server exposes.
pub fn router() -> Router {
    Router::new().route("/api/health", get(routes::health::health))
}
