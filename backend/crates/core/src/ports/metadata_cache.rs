//! A durable cache for metadata-provider responses (`MetadataProvider`).
//!
//! The legacy code cached TMDB/TVDB enrichment for 24 hours in memory, and a
//! single outage was then cached too (`specs/search.md` rule 15). This port is
//! the same idea with two differences: it is a store (it survives a restart)
//! and only successful responses are written, so an outage never becomes a
//! cached negative.
//!
//! Adapters own the key shape and the per-kind expiry; this port only moves
//! JSON text and time. A value is never a secret: provider API keys are not
//! part of any response body.

use async_trait::async_trait;

use crate::domain::{time::Timestamp, CoreError};

/// Cached provider responses by key, with an expiry per entry.
#[async_trait]
pub trait MetadataCache: Send + Sync {
    /// The value stored under `key`, when it exists and has not expired.
    /// A missing or expired entry reads as `None`, never as an error.
    async fn get(&self, key: &str) -> Result<Option<String>, CoreError>;

    /// Stores the value under `key` until `expires_at`. Overwrites any prior
    /// entry, including an expired one.
    async fn put(&self, key: &str, value: &str, expires_at: Timestamp) -> Result<(), CoreError>;

    /// Drops every entry that has expired, and returns how many went. Cheap
    /// enough to run on a timer.
    async fn remove_expired(&self, now: Timestamp) -> Result<u64, CoreError>;
}
