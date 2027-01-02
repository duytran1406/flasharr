//! Health invokes the official API probe, never an installed binary or updater.

use async_trait::async_trait;
use flasharr_core::{
    app::plugins::HEALTH_CHECK_TIMEOUT,
    domain::ErrorClass,
    ports::{ProviderHealth, ProviderStatus, youtube::YouTubeProvider},
};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

pub struct YouTubeHealth {
    provider: Arc<dyn YouTubeProvider>,
}

impl YouTubeHealth {
    pub fn new(provider: Arc<dyn YouTubeProvider>) -> Self {
        Self { provider }
    }
}

#[async_trait]
impl ProviderHealth for YouTubeHealth {
    async fn check(&self) -> ProviderStatus {
        let started = Instant::now();
        let limit = HEALTH_CHECK_TIMEOUT
            .saturating_sub(Duration::from_millis(500))
            .max(Duration::from_millis(1));
        let (healthy, message) = match tokio::time::timeout(limit, self.provider.test()).await {
            Ok(Ok(())) => (true, "YouTube Data API answered."),
            Ok(Err(error)) => (
                false,
                match error.class() {
                    ErrorClass::Auth => "YouTube refused the API key.",
                    ErrorClass::RateLimited { .. } => "YouTube API quota or rate limit reached.",
                    ErrorClass::Invalid => "YouTube configuration is invalid.",
                    ErrorClass::Unavailable => "YouTube API is unavailable.",
                    _ => "YouTube API health check failed.",
                },
            ),
            Err(_) => (false, "YouTube API did not answer in time."),
        };
        ProviderStatus {
            healthy,
            message: message.to_owned(),
            latency_ms: u64::try_from(started.elapsed().as_millis()).ok(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flasharr_core::domain::{
        CoreError,
        youtube::{YouTubeItem, YouTubePlayback},
    };

    struct Probe {
        healthy: bool,
        pending: bool,
    }

    #[async_trait]
    impl YouTubeProvider for Probe {
        async fn search(&self, _: &str, _: &str, _: u8) -> Result<Vec<YouTubeItem>, CoreError> {
            Err(CoreError::unavailable("unused"))
        }
        async fn video(&self, _: &str) -> Result<YouTubeItem, CoreError> {
            Err(CoreError::unavailable("unused"))
        }
        async fn transcript(&self, _: &str) -> Result<String, CoreError> {
            Err(CoreError::unavailable("unused"))
        }
        async fn materialize(&self, _: &str) -> Result<YouTubePlayback, CoreError> {
            Err(CoreError::unavailable("unused"))
        }
        async fn test(&self) -> Result<(), CoreError> {
            if self.pending {
                return std::future::pending().await;
            }
            if self.healthy {
                Ok(())
            } else {
                Err(CoreError::auth("synthetic-secret"))
            }
        }
    }

    #[tokio::test]
    async fn health_uses_probe_and_redacts_errors() {
        let healthy = YouTubeHealth::new(Arc::new(Probe {
            healthy: true,
            pending: false,
        }));
        assert!(healthy.check().await.healthy);
        let failed = YouTubeHealth::new(Arc::new(Probe {
            healthy: false,
            pending: false,
        }));
        let result = failed.check().await;
        assert!(!result.healthy);
        assert_eq!(result.message, "YouTube refused the API key.");
        assert!(!result.message.contains("synthetic-secret"));
    }

    #[tokio::test(start_paused = true)]
    async fn hanging_probe_is_bounded() {
        let health = YouTubeHealth::new(Arc::new(Probe {
            healthy: false,
            pending: true,
        }));
        let result = health.check().await;
        assert!(!result.healthy);
        assert_eq!(result.message, "YouTube API did not answer in time.");
    }
}
