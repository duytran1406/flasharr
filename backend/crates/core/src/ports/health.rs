//! Health checks shown in settings and on the status page.

use async_trait::async_trait;

/// The result of one health check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderStatus {
    pub healthy: bool,
    /// For people; never contains a secret.
    pub message: String,
    pub latency_ms: Option<u64>,
}

/// Anything that can check its own connection: every plugin instance.
#[async_trait]
pub trait ProviderHealth: Send + Sync {
    /// Checks the connection and the credentials. Never panics and never returns
    /// an error: a failure is an unhealthy status. Must finish within 10 seconds.
    async fn check(&self) -> ProviderStatus;
}
