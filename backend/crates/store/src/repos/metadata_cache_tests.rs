//! Tests of the SQLite metadata cache.

use flasharr_core::{domain::time::Timestamp, ports::MetadataCache};

use super::SqliteMetadataCache;
use crate::repos::test_store;

const FAR_FUTURE: i64 = 4_102_444_800_000; // 2100-01-01
const PAST: i64 = 1_000; // 1970-01-01

async fn cache() -> SqliteMetadataCache {
    let (_dir, store) = test_store().await;
    SqliteMetadataCache::new(store)
}

#[tokio::test]
async fn a_fresh_entry_reads_back_and_is_overwritten() {
    let cache = cache().await;
    assert_eq!(cache.get("tmdb:details:movie:550").await.unwrap(), None);
    cache
        .put(
            "tmdb:details:movie:550",
            r#"{"id":550}"#,
            Timestamp(FAR_FUTURE),
        )
        .await
        .unwrap();
    assert_eq!(
        cache
            .get("tmdb:details:movie:550")
            .await
            .unwrap()
            .as_deref(),
        Some(r#"{"id":550}"#)
    );
    cache
        .put(
            "tmdb:details:movie:550",
            r#"{"id":551}"#,
            Timestamp(FAR_FUTURE),
        )
        .await
        .unwrap();
    assert_eq!(
        cache
            .get("tmdb:details:movie:550")
            .await
            .unwrap()
            .as_deref(),
        Some(r#"{"id":551}"#)
    );
}

#[tokio::test]
async fn an_expired_entry_reads_as_missing() {
    let cache = cache().await;
    cache
        .put("tvdb:find:tt0903747", "{}", Timestamp(PAST))
        .await
        .unwrap();
    assert_eq!(cache.get("tvdb:find:tt0903747").await.unwrap(), None);
}

#[tokio::test]
async fn removing_expired_drops_only_those() {
    let cache = cache().await;
    cache.put("a:old", "1", Timestamp(PAST)).await.unwrap();
    cache
        .put("a:new", "2", Timestamp(FAR_FUTURE))
        .await
        .unwrap();
    let removed = cache.remove_expired(Timestamp(1_500)).await.unwrap();
    assert_eq!(removed, 1);
    assert_eq!(cache.get("a:old").await.unwrap(), None);
    assert_eq!(cache.get("a:new").await.unwrap().as_deref(), Some("2"));
    // Removing again finds nothing: an already-missing entry is not an error.
    assert_eq!(cache.remove_expired(Timestamp(1_500)).await.unwrap(), 0);
}
