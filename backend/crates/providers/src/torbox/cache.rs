//! [`CacheChecker`] for TorBox (`specs/torrent-debrid.md` T4-T8, B-TOR-10).
//!
//! Hashes are batched at [`BATCH_SIZE`] (T4; the API has no documented limit,
//! but we cap at 100 to stay polite). A slow or failing check is `Unavailable`
//! so the search never waits for it (A-M4-1, B-SRCH-08).

use std::sync::Arc;

use async_trait::async_trait;
use flasharr_core::{
    domain::{ids::ProviderId, info_hash::InfoHash, CoreError},
    ports::{CacheChecker, CacheStatus},
};

use super::client::TorBoxClient;

/// Maximum hashes sent in one `checkcached` call (T4, B-TOR-10).
pub const BATCH_SIZE: usize = 100;

/// TorBox cache check for one configured account.
pub struct TorBoxCache {
    id: ProviderId,
    client: Arc<TorBoxClient>,
}

impl TorBoxCache {
    pub fn new(id: ProviderId, client: Arc<TorBoxClient>) -> Self {
        Self { id, client }
    }
}

#[async_trait]
impl CacheChecker for TorBoxCache {
    fn id(&self) -> ProviderId {
        self.id.clone()
    }

    fn max_batch(&self) -> usize {
        BATCH_SIZE
    }

    async fn check(&self, hashes: &[InfoHash]) -> Result<Vec<CacheStatus>, CoreError> {
        let raw: Vec<String> = hashes.iter().map(|hash| hash.to_string()).collect();
        let hits = self.client.check_cached(&raw).await?;
        let results = hits
            .into_iter()
            .filter_map(|hit| {
                let hash = InfoHash::parse(&hit.hash).ok()?;
                let raw_files: Vec<(Option<u64>, String, Option<String>, u64)> = hit
                    .files
                    .iter()
                    .map(|f| (None, f.name.clone(), f.short_name.clone(), f.size))
                    .collect();
                let root_name = hit.name.as_deref().unwrap_or("");
                let files = flasharr_core::domain::release::analyze_pack_files(root_name, &raw_files);
                Some(CacheStatus {
                    hash,
                    cached: true,
                    files,
                })
            })
            .collect();
        Ok(results)
    }
}

#[cfg(test)]
mod tests;
