//! qBittorrent health check: login once, then read the version.
//!
//! B-TOR-16: the version endpoints are called on connect, not on every poll.
//! The check is the connect.

use std::sync::Arc;

use async_trait::async_trait;
use flasharr_core::ports::{ProviderHealth, ProviderStatus};

use super::client::QBitClient;

/// The health check for one qBittorrent instance.
pub struct QBitHealth {
    client: Arc<QBitClient>,
}

impl QBitHealth {
    pub fn new(client: Arc<QBitClient>) -> Self {
        Self { client }
    }
}

#[async_trait]
impl ProviderHealth for QBitHealth {
    async fn check(&self) -> ProviderStatus {
        let started = std::time::Instant::now();
        match self.client.app_info().await {
            Ok(info) => ProviderStatus {
                healthy: true,
                message: format!(
                    "qBittorrent {} (Web API {}) answered.",
                    info.version, info.webapi_version
                ),
                latency_ms: Some(started.elapsed().as_millis() as u64),
            },
            Err(error) => ProviderStatus {
                healthy: false,
                message: error.message().to_owned(),
                latency_ms: Some(started.elapsed().as_millis() as u64),
            },
        }
    }
}
