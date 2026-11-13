//! `ProviderHealth` for a TVDB key: a login says whether the key works.
//!
//! The legacy settings screen probed TVDB with a search before saving a key
//! (`api/metadata_settings.rs:240-262`). Here the check logs in: a bad key
//! answers 401 or 403 (`Auth`), a good one a token.

use std::time::Instant;

use async_trait::async_trait;
use flasharr_core::{
    app::plugins::HEALTH_CHECK_TIMEOUT,
    domain::ErrorClass,
    ports::{ProviderHealth, ProviderStatus},
};

use flasharr_core::ports::api_key::KeySource;

use super::{client::TvdbClient, PROVIDER};

/// Health of one TVDB key.
pub struct TvdbHealth {
    client: TvdbClient,
    /// Where the key came from, named in the status (B-SEC-15).
    source: KeySource,
}

impl TvdbHealth {
    pub fn new(client: TvdbClient, source: KeySource) -> Self {
        Self { client, source }
    }

    async fn status(&self) -> ProviderStatus {
        let started = Instant::now();
        let latency = || u64::try_from(started.elapsed().as_millis()).ok();
        match self.client.login().await {
            Ok(_) => ProviderStatus {
                healthy: true,
                message: format!("TVDB answered ({}).", key_from(self.source)),
                latency_ms: latency(),
            },
            Err(error) if error.class() == &ErrorClass::Auth => ProviderStatus {
                healthy: false,
                message: "TVDB refused the API key.".to_owned(),
                latency_ms: latency(),
            },
            Err(error) => ProviderStatus {
                healthy: false,
                message: format!("{PROVIDER}: {error}"),
                latency_ms: latency(),
            },
        }
    }
}

/// How the key's source is named in the status message.
fn key_from(source: KeySource) -> &'static str {
    match source {
        KeySource::Instance => "key from the instance settings",
        KeySource::Process => "key from the environment",
    }
}

#[async_trait]
impl ProviderHealth for TvdbHealth {
    async fn check(&self) -> ProviderStatus {
        let limit = HEALTH_CHECK_TIMEOUT
            .saturating_sub(std::time::Duration::from_millis(500))
            .max(std::time::Duration::from_millis(1));
        match tokio::time::timeout(limit, self.status()).await {
            Ok(status) => status,
            Err(_) => ProviderStatus {
                healthy: false,
                message: "TVDB did not answer in time.".to_owned(),
                latency_ms: u64::try_from(limit.as_millis()).ok(),
            },
        }
    }
}
