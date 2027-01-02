//! Typed wire contract for authenticated, official-API YouTube browsing.

use flasharr_core::domain::youtube::{YouTubeItem, YouTubePlayback};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
#[serde(deny_unknown_fields)]
pub struct YouTubeSearchQueryDto {
    pub q: String,
    pub kind: Option<String>,
    pub limit: Option<u8>,
}

impl YouTubeSearchQueryDto {
    pub fn validate(self) -> Result<(String, String, u8), &'static str> {
        let q = self.q.trim();
        if q.is_empty() || q.chars().count() > 500 || q.chars().any(char::is_control) {
            return Err("q must contain 1..500 characters without control characters.");
        }
        let kind = self.kind.as_deref().unwrap_or("video");
        if !matches!(kind, "video" | "channel" | "playlist") {
            return Err("kind must be video, channel, or playlist.");
        }
        let limit = self.limit.unwrap_or(20);
        if !(1..=50).contains(&limit) {
            return Err("limit must be between 1 and 50.");
        }
        Ok((q.to_owned(), kind.to_owned(), limit))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct YouTubeItemDto {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub channel_id: String,
    pub channel_name: String,
    pub description: String,
    #[ts(type = "number | null")]
    pub duration_secs: Option<u64>,
    #[ts(type = "number | null")]
    pub view_count: Option<u64>,
    pub is_short: Option<bool>,
    pub is_live: Option<bool>,
    pub published_at: Option<String>,
    pub thumbnails: Vec<String>,
}

impl From<YouTubeItem> for YouTubeItemDto {
    fn from(item: YouTubeItem) -> Self {
        Self {
            id: item.id,
            kind: item.kind,
            title: item.title,
            channel_id: item.channel_id,
            channel_name: item.channel_name,
            description: item.description,
            duration_secs: item.duration_secs,
            view_count: item.view_count,
            is_short: item.is_short,
            is_live: item.is_live,
            published_at: item.published_at,
            thumbnails: item.thumbnails,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct YouTubeTranscriptDto {
    pub video_id: String,
    pub transcript: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
#[serde(deny_unknown_fields)]
pub struct YouTubeMaterializeRequestDto {
    pub video_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct YouTubePlaybackDto {
    pub video_id: String,
    pub embed_url: String,
}

impl From<YouTubePlayback> for YouTubePlaybackDto {
    fn from(playback: YouTubePlayback) -> Self {
        Self {
            video_id: playback.video_id,
            embed_url: playback.embed_url,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct YouTubeTestResponseDto {
    pub ok: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn query(q: &str, kind: Option<&str>, limit: Option<u8>) -> YouTubeSearchQueryDto {
        YouTubeSearchQueryDto {
            q: q.into(),
            kind: kind.map(str::to_owned),
            limit,
        }
    }

    #[test]
    fn validates_search_boundaries() -> Result<(), &'static str> {
        assert_eq!(
            query(" example ", None, None).validate()?,
            ("example".into(), "video".into(), 20)
        );
        assert!(query(" ", None, None).validate().is_err());
        assert!(query(&"x".repeat(501), None, None).validate().is_err());
        assert!(query("x\ny", None, None).validate().is_err());
        assert!(query("x", Some("stream"), None).validate().is_err());
        for limit in [0, 51, 255] {
            assert!(query("x", None, Some(limit)).validate().is_err());
        }
        for kind in ["video", "channel", "playlist"] {
            assert!(query("x", Some(kind), Some(50)).validate().is_ok());
        }
        Ok(())
    }

    #[test]
    fn rejects_secret_and_updater_inputs() {
        assert!(
            serde_json::from_str::<YouTubeMaterializeRequestDto>(
                r#"{"video_id":"AbC012_-xyz","api_key":"synthetic"}"#
            )
            .is_err()
        );
        assert!(
            serde_json::from_str::<YouTubeMaterializeRequestDto>(
                r#"{"video_id":"AbC012_-xyz","update":true}"#
            )
            .is_err()
        );
    }
}
