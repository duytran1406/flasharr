//! Cached metadata-provider responses over the `metadata_cache` table
//! (migration 0004, task M3-1).

use async_trait::async_trait;
use flasharr_core::{
    domain::{time::Timestamp, CoreError},
    ports::MetadataCache,
};
use rusqlite::{params, OptionalExtension};

use crate::Store;

/// [`MetadataCache`] over SQLite.
///
/// A read of a missing or expired entry is `Ok(None)`: a cache problem never
/// becomes a failed lookup, the provider is simply asked again. The value is
/// plain JSON text a provider returned; it never contains a key.
#[derive(Clone, Debug)]
pub struct SqliteMetadataCache {
    store: Store,
}

impl SqliteMetadataCache {
    pub fn new(store: Store) -> Self {
        Self { store }
    }
}

#[async_trait]
impl MetadataCache for SqliteMetadataCache {
    async fn get(&self, key: &str) -> Result<Option<String>, CoreError> {
        let key = key.to_owned();
        let row: Option<(String, i64)> = self
            .store
            .run(move |conn| {
                Ok(conn
                    .query_row(
                        "SELECT value_json, expires_at FROM metadata_cache WHERE key = ?1",
                        [key],
                        |row| Ok((row.get(0)?, row.get(1)?)),
                    )
                    .optional()?)
            })
            .await?;
        let now = crate::pool::now().millis();
        Ok(row
            .filter(|(_, expires_at)| *expires_at > now)
            .map(|(value, _)| value))
    }

    async fn put(&self, key: &str, value: &str, expires_at: Timestamp) -> Result<(), CoreError> {
        let (key, value) = (key.to_owned(), value.to_owned());
        self.store
            .run(move |conn| {
                conn.execute(
                    "INSERT INTO metadata_cache (key, value_json, expires_at)
                     VALUES (?1, ?2, ?3)
                     ON CONFLICT (key) DO UPDATE SET value_json = excluded.value_json,
                         expires_at = excluded.expires_at",
                    params![key, value, expires_at.millis()],
                )?;
                Ok(())
            })
            .await
    }

    async fn remove_expired(&self, now: Timestamp) -> Result<u64, CoreError> {
        let millis = now.millis();
        self.store
            .run(move |conn| {
                let removed = conn.execute(
                    "DELETE FROM metadata_cache WHERE expires_at <= ?1",
                    [millis],
                )?;
                Ok(u64::try_from(removed).unwrap_or(u64::MAX))
            })
            .await
    }
}

#[cfg(test)]
#[path = "metadata_cache_tests.rs"]
mod tests;
