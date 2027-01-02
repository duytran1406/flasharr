//! Official YouTube metadata and embed adapter; no stream extraction or updater.

use async_trait::async_trait;
use flasharr_core::{
    domain::{
        CoreError,
        youtube::{YouTubeItem, YouTubePlayback},
    },
    ports::youtube::YouTubeProvider,
};

use super::{innertube::YouTubeClient, materialize};

/// One configured API key. Persistence/encryption belongs to the secret store.
pub struct YouTubeSource {
    client: YouTubeClient,
}

impl YouTubeSource {
    pub fn new(api_key: String) -> Self {
        Self {
            client: YouTubeClient::new(api_key),
        }
    }
}

#[async_trait]
impl YouTubeProvider for YouTubeSource {
    async fn search(&self, q: &str, kind: &str, limit: u8) -> Result<Vec<YouTubeItem>, CoreError> {
        self.client.search(q, kind, limit).await
    }

    async fn video(&self, id: &str) -> Result<YouTubeItem, CoreError> {
        self.client.video(id).await
    }

    async fn transcript(&self, id: &str) -> Result<String, CoreError> {
        self.client.transcript(id).await
    }

    async fn materialize(&self, id: &str) -> Result<YouTubePlayback, CoreError> {
        materialize::playback(id)
    }

    async fn test(&self) -> Result<(), CoreError> {
        self.client.test().await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn embed_is_official_and_requires_no_api_call() -> Result<(), CoreError> {
        let source = YouTubeSource::new(String::new());
        let result = source.materialize("AbC012_-xyz").await?;
        assert_eq!(result.video_id, "AbC012_-xyz");
        assert_eq!(
            result.embed_url,
            "https://www.youtube.com/embed/AbC012_-xyz"
        );
        assert!(
            source
                .materialize("https://example.com/video")
                .await
                .is_err()
        );
        Ok(())
    }
}
