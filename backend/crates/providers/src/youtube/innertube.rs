//! Historical module name; ONLY the documented YouTube Data API v3 is used.
//! https://developers.google.com/youtube/v3/docs/search/list
//! https://developers.google.com/youtube/v3/docs/videos/list
//! https://developers.google.com/youtube/v3/docs/i18nLanguages/list
use super::{parser, transcript};
use crate::common::http::{HttpProfile, RedirectRule, build_client};
use flasharr_core::domain::{CoreError, youtube::YouTubeItem};
use reqwest::{Client, StatusCode, header::HeaderValue};
use serde_json::Value;
use std::time::Duration;

const API: &str = "https://www.googleapis.com/youtube/v3/";
const MAX_BODY: usize = 4 * 1024 * 1024;

pub struct YouTubeClient {
    api_key: String,
    http: Result<Client, CoreError>,
}

impl YouTubeClient {
    pub fn new(api_key: String) -> Self {
        Self {
            api_key,
            http: build_client(&HttpProfile {
                name: "youtube",
                timeout: Duration::from_secs(15),
                connect_timeout: Duration::from_secs(5),
                user_agent: "flasharr",
                redirects: RedirectRule::Never,
            }),
        }
    }

    pub async fn search(
        &self,
        q: &str,
        kind: &str,
        limit: u8,
    ) -> Result<Vec<YouTubeItem>, CoreError> {
        if q.trim().is_empty() || q.len() > 500 || !(1..=50).contains(&limit) {
            return Err(CoreError::invalid(
                "YouTube search requires query (1-500 bytes) and limit (1-50)",
            ));
        }
        if !matches!(kind, "video" | "channel" | "playlist") {
            return Err(CoreError::invalid(
                "YouTube kind must be video, channel, or playlist",
            ));
        }
        let body = self
            .get(
                "search",
                &[
                    ("part", "snippet"),
                    ("q", q),
                    ("type", kind),
                    ("maxResults", &limit.to_string()),
                ],
            )
            .await?;
        parser::items(&body)
    }

    pub async fn video(&self, id: &str) -> Result<YouTubeItem, CoreError> {
        validate_video_id(id)?;
        let body = self
            .get(
                "videos",
                &[("part", "snippet,contentDetails,statistics"), ("id", id)],
            )
            .await?;
        parser::items(&body)?
            .into_iter()
            .next()
            .ok_or_else(|| CoreError::not_found("YouTube video unavailable"))
    }

    pub async fn transcript(&self, id: &str) -> Result<String, CoreError> {
        validate_video_id(id)?;
        Err(transcript::unavailable())
    }

    pub async fn test(&self) -> Result<(), CoreError> {
        let body = self.get("i18nLanguages", &[("part", "snippet")]).await?;
        if !body["items"].is_array() {
            return Err(CoreError::unavailable(
                "YouTube returned malformed health response",
            ));
        }
        Ok(())
    }

    async fn get(&self, endpoint: &str, params: &[(&str, &str)]) -> Result<Value, CoreError> {
        let key = credential(&self.api_key)?;
        let client = self.http.as_ref().map_err(Clone::clone)?;
        let mut response = client
            .get(format!("{API}{endpoint}"))
            .header("x-goog-api-key", key)
            .query(params)
            .send()
            .await
            .map_err(|_| CoreError::transient("YouTube API transport failed"))?;
        let status = response.status();
        if !status.is_success() {
            return Err(status_error(status));
        }
        if response
            .content_length()
            .is_some_and(|size| size > MAX_BODY as u64)
        {
            return Err(CoreError::unavailable(
                "YouTube API response exceeds size limit",
            ));
        }
        let mut body = Vec::new();
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|_| CoreError::transient("YouTube API response interrupted"))?
        {
            if chunk.len() > MAX_BODY.saturating_sub(body.len()) {
                return Err(CoreError::unavailable(
                    "YouTube API response exceeds size limit",
                ));
            }
            body.extend_from_slice(&chunk);
        }
        let value: Value = serde_json::from_slice(&body)
            .map_err(|_| CoreError::unavailable("YouTube API returned invalid JSON"))?;
        if value.get("error").is_some() {
            return Err(CoreError::unavailable("YouTube API rejected request"));
        }
        Ok(value)
    }
}

fn credential(key: &str) -> Result<HeaderValue, CoreError> {
    if key.is_empty() || key.len() > 512 || key.bytes().any(|b| !b.is_ascii_graphic()) {
        return Err(CoreError::auth("YouTube API key missing or invalid"));
    }
    let mut header =
        HeaderValue::from_str(key).map_err(|_| CoreError::auth("YouTube API key invalid"))?;
    header.set_sensitive(true);
    Ok(header)
}

fn validate_video_id(id: &str) -> Result<(), CoreError> {
    if id.len() != 11
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        return Err(CoreError::invalid(
            "YouTube video ID must contain 11 URL-safe characters",
        ));
    }
    Ok(())
}

fn status_error(status: StatusCode) -> CoreError {
    match status {
        StatusCode::UNAUTHORIZED => CoreError::auth("YouTube API key rejected"),
        StatusCode::FORBIDDEN => {
            CoreError::unavailable("YouTube API permission denied or quota exhausted")
        }
        StatusCode::TOO_MANY_REQUESTS => {
            CoreError::rate_limited(Duration::from_secs(60), "YouTube API rate limited")
        }
        StatusCode::NOT_FOUND => CoreError::not_found("YouTube API resource unavailable"),
        _ if status.is_server_error() => {
            CoreError::transient("YouTube API temporarily unavailable")
        }
        _ => CoreError::unavailable("YouTube API request rejected"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_inputs_without_exposing_credentials() -> Result<(), CoreError> {
        assert!(validate_video_id("fixture1234").is_ok());
        assert!(validate_video_id("../secret").is_err());
        assert!(credential("fake\nkey").is_err());
        assert!(credential("").is_err());
        assert!(credential("synthetic-key")?.is_sensitive());
        Ok(())
    }

    #[tokio::test]
    async fn rejects_unsupported_requests_before_network() {
        let client = YouTubeClient::new(String::new());
        assert!(client.search("q", "unsupported", 1).await.is_err());
        assert!(client.search("", "video", 1).await.is_err());
        assert!(client.search("q", "video", 51).await.is_err());
        assert!(client.video("invalid").await.is_err());
        let result = client.transcript("fixture1234").await;
        assert!(
            matches!(result, Err(error) if error.class() == &flasharr_core::domain::ErrorClass::Unavailable)
        );
    }
}
