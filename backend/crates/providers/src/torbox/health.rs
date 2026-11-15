//! TorBox health check: the account's own profile endpoint.

use std::sync::Arc;

use async_trait::async_trait;
use flasharr_core::ports::{ProviderHealth, ProviderStatus};

use super::client::TorBoxClient;

pub struct TorBoxHealth {
    client: Arc<TorBoxClient>,
}

impl TorBoxHealth {
    pub fn new(client: Arc<TorBoxClient>) -> Self {
        Self { client }
    }
}

#[async_trait]
impl ProviderHealth for TorBoxHealth {
    async fn check(&self) -> ProviderStatus {
        let started = std::time::Instant::now();
        match self.client.profile().await {
            Ok(profile) => ProviderStatus {
                healthy: true,
                // The plan name is public on TorBox; the email is not shown.
                message: format!("TorBox answered for plan {}.", profile.plan),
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
