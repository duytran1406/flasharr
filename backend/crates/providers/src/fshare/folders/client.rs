//! The HTTP client of the folder crawler: retries, back-off and the request
//! concurrency limit (task M3-4 part B, `specs/fshare.md` rule 38).
//!
//! The semaphore permit is held only for the request and dropped before any
//! back-off sleep (rule 38 FIX: the legacy code held it while sleeping, which
//! stalled every other folder).

use std::{sync::Arc, time::Duration};

use flasharr_core::domain::CoreError;
use reqwest::{Client, StatusCode, Url};
use tokio::sync::Semaphore;

use super::{
    crawler::{PER_PAGE, REQUEST_CONCURRENCY},
    model::FolderApiItem,
    parse::{parse_file_response, parse_folder_response},
};
use crate::common::http::{transport_error, HttpProfile, RedirectRule};

pub(super) const MAX_ATTEMPTS: u32 = 7;
pub(super) const BACKOFF_BASE: Duration = Duration::from_millis(500);
pub(super) const BACKOFF_MAX: Duration = Duration::from_secs(30);

/// The HTTP client of the crawler: one method per call it makes.
pub struct FolderClient {
    web_base: Url,
    client: Client,
    semaphore: Arc<Semaphore>,
}

impl FolderClient {
    /// Builds the client. No network I/O.
    pub fn new(web_base: Url) -> Result<Self, CoreError> {
        let profile = HttpProfile {
            name: "fshare-folder-crawl",
            timeout: Duration::from_secs(15),
            connect_timeout: Duration::from_secs(10),
            user_agent: "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36",
            redirects: RedirectRule::Never,
        };
        Ok(Self {
            web_base,
            client: crate::common::http::build_client(&profile)?,
            semaphore: Arc::new(Semaphore::new(REQUEST_CONCURRENCY)),
        })
    }

    /// `GET /api/v3/files/folder?linkcode=...&sort=type&page=...` (X10), with
    /// the rule-38 retry schedule.
    pub async fn fetch_page(
        &self,
        code: &str,
        token: Option<&str>,
        page: u32,
    ) -> Result<(Vec<FolderApiItem>, bool), CoreError> {
        let mut url = self
            .web_base
            .join("/api/v3/files/folder")
            .map_err(|_| CoreError::permanent("invalid Fshare web URL"))?;
        {
            let mut query = url.query_pairs_mut();
            query.append_pair("linkcode", code);
            query.append_pair("sort", "type");
            query.append_pair("page", &page.to_string());
            query.append_pair("per-page", &PER_PAGE.to_string());
            if let Some(token) = token {
                query.append_pair("token", token);
            }
        }

        let mut attempts: u32 = 0;
        loop {
            attempts += 1;
            // The permit is held only for the request, and dropped before any
            // back-off sleep (rule 38 FIX: back-off must not stall other folders).
            let response = self.request(&url).await?;
            let status = response.status();
            if is_retry_status(status) {
                if attempts < MAX_ATTEMPTS {
                    sleep_backoff(attempts).await;
                    continue;
                }
                return Err(CoreError::unavailable(format!(
                    "fshare: folder page failed with HTTP {} after {MAX_ATTEMPTS} attempts",
                    status.as_u16()
                )));
            }
            if !status.is_success() {
                return Err(CoreError::unavailable(format!(
                    "fshare: folder page failed with HTTP {}",
                    status.as_u16()
                )));
            }
            let text = response
                .text()
                .await
                .map_err(|error| transport_error("fshare", "folder page", &error))?;
            return parse_folder_response(&text);
        }
    }

    /// `GET /api/v3/files/folder?linkcode=<file code>` for a single file (X10,
    /// file form).
    pub async fn fetch_file(&self, code: &str) -> Result<FolderApiItem, CoreError> {
        let mut url = self
            .web_base
            .join("/api/v3/files/folder")
            .map_err(|_| CoreError::permanent("invalid Fshare web URL"))?;
        url.query_pairs_mut().append_pair("linkcode", code);
        let response = self.request(&url).await?;
        if response.status() == StatusCode::NOT_FOUND {
            return Err(CoreError::not_found("fshare: file not found"));
        }
        if !response.status().is_success() {
            return Err(CoreError::unavailable(format!(
                "fshare: file information failed with HTTP {}",
                response.status().as_u16()
            )));
        }
        let text = response
            .text()
            .await
            .map_err(|error| transport_error("fshare", "file information", &error))?;
        parse_file_response(&text)
    }

    /// One bounded request. The permit is released at the end of this function.
    async fn request(&self, url: &Url) -> Result<reqwest::Response, CoreError> {
        let _permit = self
            .semaphore
            .clone()
            .acquire_owned()
            .await
            .map_err(|_| CoreError::unavailable("the crawl is shutting down"))?;
        self.client
            .get(url.clone())
            .send()
            .await
            .map_err(|error| transport_error("fshare", "folder page", &error))
    }
}

fn is_retry_status(status: StatusCode) -> bool {
    matches!(
        status,
        StatusCode::TOO_MANY_REQUESTS
            | StatusCode::INTERNAL_SERVER_ERROR
            | StatusCode::BAD_GATEWAY
            | StatusCode::SERVICE_UNAVAILABLE
            | StatusCode::GATEWAY_TIMEOUT
    )
}

/// Rule-38 back-off: base × 2^(attempt−1), capped, ±1/3 jitter. Purely additive
/// jitter so the wait never goes below the base.
async fn sleep_backoff(attempt: u32) {
    let shift = attempt.saturating_sub(1).min(16);
    let base = BACKOFF_BASE.saturating_mul(1u32 << shift).min(BACKOFF_MAX);
    let jitter = base / 3;
    let max = jitter.as_millis() as u64;
    let extra = if max == 0 {
        0
    } else {
        rand::Rng::gen_range(&mut rand::thread_rng(), 0..=max)
    };
    tokio::time::sleep(base + Duration::from_millis(extra)).await;
}

#[cfg(test)]
#[path = "client_tests.rs"]
mod tests;
