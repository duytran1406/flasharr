//! Debrid cache checks: does a service already hold a torrent?

use async_trait::async_trait;

use crate::domain::{ids::ProviderId, info_hash::InfoHash, CoreError};

/// The answer for one hash.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CacheStatus {
    pub hash: InfoHash,
    pub cached: bool,
    /// Verified primary media files returned when the checker supports `list_files`.
    pub files: Vec<crate::domain::search::PackFileInfo>,
}

/// One configured debrid account that can answer cache checks.
#[async_trait]
pub trait CacheChecker: Send + Sync {
    /// The configured instance.
    fn id(&self) -> ProviderId;

    /// The largest number of hashes [`CacheChecker::check`] accepts in one call.
    fn max_batch(&self) -> usize;

    /// Checks up to [`CacheChecker::max_batch`] hashes.
    ///
    /// Returns one status per hash it could answer for; a hash missing from the
    /// result is unknown, not "not cached". Read-only and idempotent.
    async fn check(&self, hashes: &[InfoHash]) -> Result<Vec<CacheStatus>, CoreError>;
}
