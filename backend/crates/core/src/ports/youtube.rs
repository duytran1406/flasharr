//! Authorized metadata and official embedded playback only.

use async_trait::async_trait;

use crate::domain::{
    error::CoreError,
    youtube::{YouTubeItem, YouTubePlayback},
};

/// YouTube is stream-only: implementations must not expose download URLs.
#[async_trait]
pub trait YouTubeProvider: Send + Sync {
    async fn search(&self, q: &str, kind: &str, limit: u8) -> Result<Vec<YouTubeItem>, CoreError>;
    async fn video(&self, id: &str) -> Result<YouTubeItem, CoreError>;
    /// Return unavailable when authorized caption access is not configured.
    async fn transcript(&self, id: &str) -> Result<String, CoreError>;
    async fn materialize(&self, id: &str) -> Result<YouTubePlayback, CoreError>;
    async fn test(&self) -> Result<(), CoreError>;
}
