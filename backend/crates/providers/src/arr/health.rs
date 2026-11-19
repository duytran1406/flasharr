//! Health check for one Sonarr or Radarr instance.
//!
//! Same shape as the qBittorrent and TorBox checks: call the cheapest endpoint
//! that proves the connection and the key both work, and report a status, never
//! an error.

use std::sync::Arc;

use async_trait::async_trait;
use flasharr_core::ports::{ProviderHealth, ProviderStatus};

use super::http::ArrClient;

/// The health check for one Sonarr or Radarr instance.
pub struct ArrHealth {
    client: Arc<ArrClient>,
    /// Shown in the healthy message, `Sonarr` or `Radarr`.
    label: &'static str,
}

impl ArrHealth {
    pub fn new(client: Arc<ArrClient>, label: &'static str) -> Self {
        Self { client, label }
    }
}

#[async_trait]
impl ProviderHealth for ArrHealth {
    async fn check(&self) -> ProviderStatus {
        let started = std::time::Instant::now();
        match self.client.system_status().await {
            Ok(status) => ProviderStatus {
                healthy: true,
                message: format!(
                    "{}: {} {} answered.",
                    self.label, status.app_name, status.version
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn label_is_kept() {
        // Construction only: `check` is exercised by the contract tests.
        let client = Arc::new(
            ArrClient::new("http://127.0.0.1:1", flasharr_core::ports::Secret::new("k")).unwrap(),
        );
        let health = ArrHealth::new(client, "Sonarr");
        assert_eq!(health.label, "Sonarr");
    }
}
