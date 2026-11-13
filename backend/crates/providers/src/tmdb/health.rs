//! `ProviderHealth` for a TMDB key: one cheap call whose answer says whether
//! the key works. A bad key answers 401 (`Auth`); an instance without a key is
//! never built, so a missing key cannot appear here.

use std::time::Instant;

use async_trait::async_trait;
use flasharr_core::{
    app::plugins::HEALTH_CHECK_TIMEOUT,
    domain::ErrorClass,
    ports::{ProviderHealth, ProviderStatus},
};

use flasharr_core::ports::api_key::KeySource;

use super::{client::TmdbClient, PROVIDER};

/// Health of one TMDB key.
pub struct TmdbHealth {
    client: TmdbClient,
    /// Where the key came from, named in the status (B-SEC-15).
    source: KeySource,
}

impl TmdbHealth {
    pub fn new(client: TmdbClient, source: KeySource) -> Self {
        Self { client, source }
    }

    async fn status(&self) -> ProviderStatus {
        let started = Instant::now();
        let latency = || u64::try_from(started.elapsed().as_millis()).ok();
        // A cached answer is fine: the client has one key, so the same call
        // working recently means the key works.
        match self.client.movie_details(PROBE_ID).await {
            Ok(_) => ProviderStatus {
                healthy: true,
                message: format!("TMDB answered ({}).", key_from(self.source)),
                latency_ms: latency(),
            },
            Err(error) if error.class() == &ErrorClass::Auth => ProviderStatus {
                healthy: false,
                message: "TMDB refused the API key.".to_owned(),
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
impl ProviderHealth for TmdbHealth {
    async fn check(&self) -> ProviderStatus {
        let limit = HEALTH_CHECK_TIMEOUT
            .saturating_sub(std::time::Duration::from_millis(500))
            .max(std::time::Duration::from_millis(1));
        match tokio::time::timeout(limit, self.status()).await {
            Ok(status) => status,
            Err(_) => ProviderStatus {
                healthy: false,
                message: "TMDB did not answer in time.".to_owned(),
                latency_ms: u64::try_from(limit.as_millis()).ok(),
            },
        }
    }
}

/// The id the probe asks for: a stable record that is public, so a good key
/// answers 200 and a bad one 401.
const PROBE_ID: u32 = 550;
