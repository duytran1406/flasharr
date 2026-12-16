//! [`RssSeenStore`] port implementation for [`SqliteEmbeddedLibraryRepo`].
//!
//! Persists the 7-day RSS deduplication window in `rss_seen` (`0006_embedded_arr.sql`)
//! off the async runtime through `Store::run`.

use async_trait::async_trait;
use flasharr_core::{
    app::embedded_arr::RssSeenStore,
    domain::{time::Timestamp, CoreError},
};

use super::SqliteEmbeddedLibraryRepo;

#[async_trait]
impl RssSeenStore for SqliteEmbeddedLibraryRepo {
    async fn is_seen(&self, source_id: &str, guid: &str) -> Result<bool, CoreError> {
        self.is_rss_seen(source_id, guid).await
    }

    async fn mark_seen(
        &self,
        source_id: &str,
        guid: &str,
        seen_at_ms: i64,
    ) -> Result<bool, CoreError> {
        self.mark_rss_seen(source_id, guid, Timestamp(seen_at_ms))
            .await
    }

    async fn prune_older_than(&self, cutoff_ms: i64) -> Result<usize, CoreError> {
        self.prune_rss_seen_older_than(Timestamp(cutoff_ms)).await
    }
}
